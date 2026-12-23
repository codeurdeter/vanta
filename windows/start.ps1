# Vanta for Windows: shared Python bridge, WPF shell, no admin required.
param([Parameter(Mandatory=$true)][ValidatePattern('^[a-p]{32}$')][string]$ExtensionId)
$ErrorActionPreference = 'Stop'
if ([Threading.Thread]::CurrentThread.ApartmentState -ne 'STA') { throw 'Use Windows PowerShell with -STA.' }
$repo = Split-Path $PSScriptRoot -Parent
$data = Join-Path $env:LOCALAPPDATA 'Vanta'
New-Item -ItemType Directory -Force $data | Out-Null
Set-Content -Encoding ascii -Path (Join-Path $data 'extension-id') -Value $ExtensionId
$bytes = New-Object byte[] 32
$rng = [Security.Cryptography.RandomNumberGenerator]::Create()
try { $rng.GetBytes($bytes) } finally { $rng.Dispose() }
$token = ([BitConverter]::ToString($bytes)).Replace('-','').ToLowerInvariant()
$env:VANTA_BRIDGE_ROOT = $data
$env:VANTA_UI_TOKEN = $token
$env:VANTA_SETTINGS_PATH = Join-Path $data 'settings.json'
$py = Get-Command python.exe -ErrorAction Stop
$bridgePath = Join-Path $repo 'core/bridge.py'
$process = Start-Process -FilePath $py.Source -ArgumentList ('"' + $bridgePath + '"') -WindowStyle Hidden -PassThru
try {
    for ($i=0; $i -lt 30; $i++) {
        if ($process.HasExited) { throw 'Bridge exited. Check Python and port 9999.' }
        try {
            Invoke-RestMethod -Uri 'http://127.0.0.1:9999/ui/events?since=-1' -Headers @{'X-Vanta-UI'=$token} -TimeoutSec 1 | Out-Null
            break
        } catch { Start-Sleep -Milliseconds 150 }
    }
    & (Join-Path $PSScriptRoot 'VantaBar.ps1') -Token $token
} finally {
    if (!$process.HasExited) { Stop-Process -Id $process.Id }
    Remove-Item Env:VANTA_UI_TOKEN,Env:VANTA_BRIDGE_ROOT,Env:VANTA_SETTINGS_PATH -ErrorAction SilentlyContinue
}
