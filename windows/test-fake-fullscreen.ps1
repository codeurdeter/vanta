# Opt-in experiment; only changes the Chrome window selected by the user.
param([ValidateRange(1,15)][int]$DelaySeconds=5)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class VantaProbe {
 [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left,Top,Right,Bottom; }
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out RECT r);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int hgt,uint flags);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h,StringBuilder s,int n);
}
'@
Write-Host "Within $DelaySeconds seconds, focus a NORMAL, non-maximized Chrome window with its toolbar visible."
Write-Host 'The experiment toggles F11 once and resizes the window. Press F11 manually to undo.'
Start-Sleep -Seconds $DelaySeconds
$h=[VantaProbe]::GetForegroundWindow()
[uint32]$procId=0
$null=[VantaProbe]::GetWindowThreadProcessId($h,[ref]$procId)
$proc=Get-Process -Id $procId
$class=New-Object Text.StringBuilder 256
$null=[VantaProbe]::GetClassName($h,$class,$class.Capacity)
if($proc.ProcessName -ne 'chrome' -or $class.ToString() -ne 'Chrome_WidgetWin_1'){throw 'Not a Chrome window.'}
$before=New-Object VantaProbe+RECT
if(![VantaProbe]::GetWindowRect($h,[ref]$before)){throw 'Cannot read Chrome geometry.'}
$area=[Windows.Forms.Screen]::FromHandle($h).WorkingArea
$width=$before.Right-$before.Left
$height=$before.Bottom-$before.Top
if($width -ge $area.Width -and $height -ge $area.Height){throw 'Select a smaller normal Chrome window.'}
if([VantaProbe]::GetForegroundWindow() -ne $h){throw 'Focus changed.'}
[Windows.Forms.SendKeys]::SendWait('{F11}')
Start-Sleep -Milliseconds 600
if([VantaProbe]::GetForegroundWindow() -ne $h){throw 'Focus changed. Restore Chrome with F11 manually.'}
$x=[Math]::Max($area.Left,[Math]::Min($before.Left,$area.Right-$width))
$y=[Math]::Max($area.Top,[Math]::Min($before.Top,$area.Bottom-$height))
if(![VantaProbe]::SetWindowPos($h,[IntPtr]::Zero,$x,$y,$width,$height,0x0014)){throw 'Resize failed. Restore Chrome using F11.'}
Start-Sleep -Milliseconds 800
$after=New-Object VantaProbe+RECT
$null=[VantaProbe]::GetWindowRect($h,[ref]$after)
[pscustomobject]@{RequestedWidth=$width;RequestedHeight=$height;ActualWidth=($after.Right-$after.Left);ActualHeight=($after.Bottom-$after.Top);GeometryMatches=($after.Right-$after.Left -eq $width -and $after.Bottom-$after.Top -eq $height)}
Write-Host 'Check visually whether Chrome chrome is hidden and the page remains interactive. Geometry alone is not proof. Press F11 to restore.'
