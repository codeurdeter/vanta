param([Parameter(Mandatory=$true)][string]$Token)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationFramework,PresentationCore,WindowsBase,System.Windows.Forms,System.Net.Http
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class VantaAppBar {
 [StructLayout(LayoutKind.Sequential)] public struct RECT { public int left,top,right,bottom; }
 [StructLayout(LayoutKind.Sequential)] public struct DATA {
  public uint cbSize; public IntPtr hWnd; public uint uCallbackMessage,uEdge; public RECT rc; public IntPtr lParam;
 }
 [DllImport("shell32.dll")] static extern UIntPtr SHAppBarMessage(uint msg, ref DATA d);
 [DllImport("user32.dll")] public static extern uint RegisterWindowMessage(string s);
 [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int hgt,uint flags);
 static DATA Make(IntPtr h) { var d=new DATA(); d.cbSize=(uint)Marshal.SizeOf(typeof(DATA)); d.hWnd=h; return d; }
 public static bool Register(IntPtr h,uint callback) { var d=Make(h); d.uCallbackMessage=callback; return SHAppBarMessage(0,ref d)!=UIntPtr.Zero; }
 public static void Reserve(IntPtr h,int x,int y,int width,int height) {
  var d=Make(h); d.uEdge=0; d.rc.left=x; d.rc.top=y; d.rc.right=x+width; d.rc.bottom=y+height;
  SHAppBarMessage(2,ref d); d.rc.right=d.rc.left+width; SHAppBarMessage(3,ref d);
  SetWindowPos(h,IntPtr.Zero,d.rc.left,d.rc.top,d.rc.right-d.rc.left,d.rc.bottom-d.rc.top,0x0014);
 }
 public static void Remove(IntPtr h) { var d=Make(h); SHAppBarMessage(1,ref d); }
}
'@
[xml]$xaml=@'
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml" Title="VantaBar" WindowStyle="None" ResizeMode="NoResize" ShowInTaskbar="False" Topmost="True" Background="#18181E" Foreground="#ECECF1" Width="240">
 <Window.Resources>
  <Style TargetType="Button"><Setter Property="Background" Value="#292930"/><Setter Property="Foreground" Value="#ECECF1"/><Setter Property="Padding" Value="6"/><Setter Property="Margin" Value="2"/><Setter Property="BorderThickness" Value="0"/></Style>
  <Style TargetType="ListBox"><Setter Property="Background" Value="#18181E"/><Setter Property="Foreground" Value="#ECECF1"/><Setter Property="BorderThickness" Value="0"/></Style>
 </Window.Resources>
 <DockPanel Margin="6">
  <StackPanel DockPanel.Dock="Top">
   <TextBlock Text="VANTA" FontWeight="SemiBold" Margin="4"/>
   <UniformGrid Columns="5"><Button Name="Back">←</Button><Button Name="Next">→</Button><Button Name="Reload">↻</Button><Button Name="NewTab">+</Button><Button Name="NewPane">⊞</Button></UniformGrid>
   <TextBox Name="Address" Margin="2" Padding="5" Background="#292930" Foreground="#ECECF1"/>
   <TextBlock Name="Status" Text="Connexion…" Margin="4" Foreground="#A1A1AA"/>
   <TextBlock Text="ÉPINGLES" Margin="4" Foreground="#A1A1AA"/>
   <ListBox Name="Pins" DisplayMemberPath="name" MaxHeight="180"/>
   <TextBlock Text="ONGLETS" Margin="4" Foreground="#A1A1AA"/>
  </StackPanel>
  <StackPanel DockPanel.Dock="Bottom"><Button Name="Merge">Regrouper les fenêtres</Button><Button Name="Undo">Restaurer un onglet</Button><Button Name="Quit">Quitter Vanta</Button></StackPanel>
  <ListBox Name="Tabs" DisplayMemberPath="label"/>
 </DockPanel>
</Window>
'@
$window=[Windows.Markup.XamlReader]::Load((New-Object System.Xml.XmlNodeReader $xaml))
foreach($name in 'Back','Next','Reload','NewTab','NewPane','Address','Status','Pins','Tabs','Merge','Undo','Quit') { Set-Variable -Name $name -Value ($window.FindName($name)) }
$client=New-Object System.Net.Http.HttpClient
$client.DefaultRequestHeaders.Add('X-Vanta-UI',$Token)
$client.Timeout=[TimeSpan]::FromSeconds(15)
function Send-Vanta($op,$argsMap=@{}) {
    $payload=@{op=$op}; foreach($k in $argsMap.Keys){$payload[$k]=$argsMap[$k]}
    $body=New-Object System.Net.Http.StringContent(($payload | ConvertTo-Json -Compress -Depth 8),[Text.Encoding]::UTF8,'application/json')
    # Asynchronous HTTP; do not block WPF while browser handles the command.
    $null=$client.PostAsync('http://127.0.0.1:9999/ui/command',$body)
}
$Back.Add_Click({Send-Vanta 'go_back'})
$Next.Add_Click({Send-Vanta 'go_forward'})
$Reload.Add_Click({Send-Vanta 'reload'})
$NewTab.Add_Click({Send-Vanta 'create_tab'})
$NewPane.Add_Click({Send-Vanta 'new_pane'})
$Merge.Add_Click({Send-Vanta 'merge_panes'})
$Undo.Add_Click({Send-Vanta 'undo_close'})
$Quit.Add_Click({$window.Close()})
$Address.Add_KeyDown({
 if($_.Key -eq 'Return') {
    $value=$Address.Text.Trim()
    if($value -notmatch '^(https?://|chrome://)') {
      if($value -match '^\S+\.\S+$') {$value='https://'+$value}
      else {$value='https://www.google.com/search?q='+[Uri]::EscapeDataString($value)}
    }
    Send-Vanta 'navigate_active' @{url=$value}
 }
})
$Tabs.Add_MouseDoubleClick({if($Tabs.SelectedItem){Send-Vanta 'activate_tab' @{id=$Tabs.SelectedItem.id}}})
$Pins.Add_MouseDoubleClick({if($Pins.SelectedItem){Send-Vanta 'open_pin' @{url=$Pins.SelectedItem.url}}})
$tabsMenu=New-Object System.Windows.Controls.ContextMenu
foreach($action in @(@('Afficher','activate_tab'),@('Épingler','pin_tab'),@('Séparer','split_tab'),@('Dupliquer','duplicate_tab'),@('Son on/off','mute_tab'),@('Mettre en veille','discard_tab'),@('Fermer','close_tab'))) {
 $mi=New-Object System.Windows.Controls.MenuItem; $mi.Header=$action[0];$mi.Tag=$action[1]
 $mi.Add_Click({param($sender,$eventArgs) if($Tabs.SelectedItem){Send-Vanta $sender.Tag @{id=$Tabs.SelectedItem.id}}})
 $null=$tabsMenu.Items.Add($mi)
}
$Tabs.ContextMenu=$tabsMenu
$pinMenu=New-Object System.Windows.Controls.ContextMenu
$unpin=New-Object System.Windows.Controls.MenuItem;$unpin.Header='Désépingler'
$unpin.Add_Click({if($Pins.SelectedItem){Send-Vanta 'unpin' @{pinId=$Pins.SelectedItem.id}}})
$null=$pinMenu.Items.Add($unpin);$Pins.ContextMenu=$pinMenu
$script:revision=-1;$script:pending=$null;$script:registered=$false;$script:hwnd=[IntPtr]::Zero;$script:appWidth=240
$callback=[VantaAppBar]::RegisterWindowMessage('VantaAppBar')
function Reserve-Vanta {
 $screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
 $scale=[Windows.PresentationSource]::FromVisual($window).CompositionTarget.TransformToDevice.M11
 [VantaAppBar]::Reserve($script:hwnd,$screen.X,$screen.Y,[int]($script:appWidth*$scale),$screen.Height)
}
$hook=[Windows.Interop.HwndSourceHook]{
 param($h,$msg,$wp,$lp,[ref]$handled)
 if($msg -eq $callback -and $wp.ToInt64() -eq 1){Reserve-Vanta}
 return [IntPtr]::Zero
}
$window.Add_SourceInitialized({
 $script:hwnd=(New-Object Windows.Interop.WindowInteropHelper $window).Handle
 $source=[Windows.Interop.HwndSource]::FromHwnd($script:hwnd);$source.AddHook($hook)
 $script:registered=[VantaAppBar]::Register($script:hwnd,$callback)
 if($script:registered){Reserve-Vanta}else{$Status.Text='AppBar indisponible'}
})
$timer=New-Object Windows.Threading.DispatcherTimer
$timer.Interval=[TimeSpan]::FromMilliseconds(150)
$timer.Add_Tick({
 if($null -eq $script:pending) {
  $script:pending=$client.GetStringAsync("http://127.0.0.1:9999/ui/events?since=$script:revision")
 } elseif($script:pending.IsCompleted) {
  try {
   $s=$script:pending.GetAwaiter().GetResult() | ConvertFrom-Json
   if($script:revision -ne $s.revision) {
    $script:revision=$s.revision
    $selected=$Tabs.SelectedItem.id
    $list=@(foreach($t in $s.tabs){$t | Add-Member -NotePropertyName label -NotePropertyValue ($(if($t.paneActive){'▪ '}else{''}) + $t.title) -Force; $t})
    $Tabs.ItemsSource=$list
    $Tabs.SelectedItem=$list | Where-Object id -eq $selected | Select-Object -First 1
    $Pins.ItemsSource=@($s.settings.pins)
   }
   $Status.Text=if($s.online){'Chrome connecté'}else{'Chrome hors ligne'}
   if(!$Address.IsKeyboardFocusWithin){$a=$s.tabs | Where-Object active | Select-Object -First 1;if($a){$Address.Text=$a.url}}
  } catch {$Status.Text='Pont hors ligne'}
  $script:pending=$null
 }
})
$window.Add_Closed({$timer.Stop();if($script:registered){[VantaAppBar]::Remove($script:hwnd)};$client.Dispose()})
$timer.Start()
$null=$window.ShowDialog()
