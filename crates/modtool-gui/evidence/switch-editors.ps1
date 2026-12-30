param([string]$Exe = "target/release/modtool-gui.exe", [string]$OutDir = "target/tmp/gui-win32")
$ErrorActionPreference = "Stop"
Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class S {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lp);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, EnumProc cb, IntPtr lp);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern int GetDlgCtrlID(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageW")] public static extern IntPtr SendMessageText(IntPtr h, uint m, IntPtr w, string l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageW")] public static extern IntPtr SendMessageGetText(IntPtr h, uint m, IntPtr w, StringBuilder l);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static string Text(IntPtr h) {
    if (Class(h) == "Edit") { var sb = new StringBuilder(1024); SendMessageGetText(h, 0x000D, (IntPtr)1024, sb); return sb.ToString(); }
    var sb2 = new StringBuilder(1024); GetWindowText(h, sb2, sb2.Capacity); return sb2.ToString();
  }
  public static string Class(IntPtr h) { var sb = new StringBuilder(256); GetClassName(h, sb, sb.Capacity); return sb.ToString(); }
  public static List<IntPtr> Top(uint pid) { var l = new List<IntPtr>(); EnumWindows((h, x) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid) l.Add(h); return true; }, IntPtr.Zero); return l; }
  public static List<IntPtr> Kids(IntPtr p) { var l = new List<IntPtr>(); EnumChildWindows(p, (h, x) => { l.Add(h); return true; }, IntPtr.Zero); return l; }
  public static IntPtr ById(IntPtr p, int id) { foreach (var c in Kids(p)) if (GetDlgCtrlID(c) == id) return c; return IntPtr.Zero; }
  public static void Click(IntPtr h) { PostMessage(h, 0x00F5, IntPtr.Zero, IntPtr.Zero); }
}
'@
$log = New-Object System.Collections.Generic.List[string]
function Log($s) { Write-Output $s; $log.Add($s) }
$report = Join-Path $OutDir "report-switch.txt"
Remove-Item $report -ErrorAction SilentlyContinue
$proc = Start-Process -FilePath $Exe -ArgumentList @('--dump-report', $report, '--auto-close-ms', '60000') -PassThru
$pidInt = [uint32]$proc.Id
function Find-Main {
  foreach ($t in [S]::Top($pidInt)) {
    if ([S]::Class($t) -eq "ModToolNativeGui" -and [S]::Text($t) -eq "ModTool") { return $t }
  }
  return [IntPtr]::Zero
}
function Wait-For([scriptblock]$probe, [int]$seconds = 30) {
  $end = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $end) {
    $r = & $probe
    if ($r -ne $null -and $r -ne [IntPtr]::Zero -and $r -ne $false) { return $r }
    Start-Sleep -Milliseconds 400
  }
  return $null
}
$main = Wait-For { $w = Find-Main; if ($w -ne [IntPtr]::Zero -and [S]::Text([S]::ById($w, 1149)) -eq "1010253") { $w } } 35
if ($main -eq $null) { Log "PRODUCT_NOT_BOUND"; exit 2 }
Log ("PRODUCT bound guid=" + [S]::Text([S]::ById($main, 1149)) + " name=" + [S]::Text([S]::ById($main, 1151)))
[S]::Click([S]::ById($main, 1100))   # $DEFFARM
$farm = Wait-For { $w = Find-Main; if ($w -ne [IntPtr]::Zero -and [S]::Text([S]::ById($w, 1027)) -eq "1010262") { $w } } 35
if ($farm -eq $null) { Log "FARM_SWITCH_FAILED"; exit 3 }
Log ("FARM bound title='" + [S]::Text([S]::ById($farm, 1015)) + "' guid=" + [S]::Text([S]::ById($farm, 1027)) + " name=" + [S]::Text([S]::ById($farm, 1029)))
[S]::Click([S]::ById($farm, 1253))   # $DEFFACTORY
$factory = Wait-For { $w = Find-Main; if ($w -ne [IntPtr]::Zero -and [S]::Text([S]::ById($w, 1044)) -eq "1010280") { $w } } 35
if ($factory -eq $null) { Log "FACTORY_SWITCH_FAILED"; exit 4 }
Log ("FACTORY bound title='" + [S]::Text([S]::ById($factory, 1016)) + "' guid=" + [S]::Text([S]::ById($factory, 1044)) + " name=" + [S]::Text([S]::ById($factory, 1046)))
[S]::Click([S]::ById($factory, 1229))   # $DEFPRODUCT
$product = Wait-For { $w = Find-Main; if ($w -ne [IntPtr]::Zero -and [S]::Text([S]::ById($w, 1149)) -eq "1010253") { $w } } 35
if ($product -eq $null) { Log "PRODUCT_RETURN_FAILED"; exit 5 }
Log ("PRODUCT returned title='" + [S]::Text([S]::ById($product, 1015)) + "' guid=" + [S]::Text([S]::ById($product, 1149)) + " name=" + [S]::Text([S]::ById($product, 1151)))
[S]::PostMessage($product, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
$proc.WaitForExit(15000) | Out-Null
if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force; Log "FORCED_KILL" } else { Log ("EXIT_CODE=" + $proc.ExitCode) }
$log | Set-Content -Path (Join-Path $OutDir "switch-log.txt") -Encoding UTF8
