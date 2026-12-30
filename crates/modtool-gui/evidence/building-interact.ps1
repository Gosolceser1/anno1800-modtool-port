param(
  [string]$Exe = "target/release/modtool-gui.exe",
  [string]$OutDir = "target/tmp/gui-win32",
  [string]$Editor = "farm",
  [string]$Guid = "",
  [int]$AutoCloseMs = 60000
)
$ErrorActionPreference = "Stop"
Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class B {
  public delegate bool EnumProc(IntPtr hwnd, IntPtr lparam);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lp);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr parent, EnumProc cb, IntPtr lp);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder sb, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder sb, int n);
  [DllImport("user32.dll")] public static extern int GetDlgCtrlID(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageW")] public static extern IntPtr SendMessageText(IntPtr h, uint msg, IntPtr w, string l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageW")] public static extern IntPtr SendMessageGetText(IntPtr h, uint msg, IntPtr w, StringBuilder l);
  [DllImport("user32.dll", EntryPoint="SendMessageW")] public static extern IntPtr SendMessageRect(IntPtr h, uint msg, IntPtr w, ref RECT l);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
  public static string Text(IntPtr h) {
    if (Class(h) == "Edit") {
      var sb = new StringBuilder(4096);
      SendMessageGetText(h, 0x000D, (IntPtr)4096, sb);
      return sb.ToString();
    }
    var sb2 = new StringBuilder(4096); GetWindowText(h, sb2, sb2.Capacity); return sb2.ToString();
  }
  public static string Class(IntPtr h) { var sb = new StringBuilder(256); GetClassName(h, sb, sb.Capacity); return sb.ToString(); }
  public static List<IntPtr> TopWindows(uint pid) {
    var list = new List<IntPtr>();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid) list.Add(h); return true; }, IntPtr.Zero);
    return list;
  }
  public static List<IntPtr> Children(IntPtr parent) {
    var list = new List<IntPtr>();
    EnumChildWindows(parent, (h, l) => { list.Add(h); return true; }, IntPtr.Zero);
    return list;
  }
  public static IntPtr ChildById(IntPtr parent, int id) {
    foreach (var c in Children(parent)) { if (GetDlgCtrlID(c) == id) return c; }
    return IntPtr.Zero;
  }
  public static void Click(IntPtr h) { PostMessage(h, 0x00F5, IntPtr.Zero, IntPtr.Zero); }
  public static void Command(IntPtr parent, IntPtr child, int code) {
    int id = GetDlgCtrlID(child) & 0xFFFF;
    PostMessage(parent, 0x0111, (IntPtr)(id | (code << 16)), child);
  }
  public static void EditSet(IntPtr parent, IntPtr child, string s) {
    SendMessageText(child, 0x000C, IntPtr.Zero, s);
    Command(parent, child, 0x0300);
  }
  public static void ComboSelect(IntPtr parent, IntPtr child, int index) {
    SendMessage(child, 0x014E, (IntPtr)index, IntPtr.Zero);
    Command(parent, child, 1);
  }
  public static void TabClick(IntPtr tab, int x, int y) {
    IntPtr l = (IntPtr)((y << 16) | (x & 0xFFFF));
    PostMessage(tab, 0x0201, (IntPtr)1, l);
    PostMessage(tab, 0x0202, IntPtr.Zero, l);
  }
  public static int ItemCount(IntPtr h) { return (int)SendMessage(h, 0x1304, IntPtr.Zero, IntPtr.Zero); }
  public static int TabSel(IntPtr h) { return (int)SendMessage(h, 0x130B, IntPtr.Zero, IntPtr.Zero); }
  public static int ComboSel(IntPtr h) { return (int)SendMessage(h, 0x0147, IntPtr.Zero, IntPtr.Zero); }
  public static int Check(IntPtr h) { return (int)SendMessage(h, 0x00F0, IntPtr.Zero, IntPtr.Zero); }
}
'@
$main = [IntPtr]::Zero
$guidSuffix = if ($Guid -ne "") { "-$Guid" } else { "" }
$export = Join-Path $OutDir "export-$Editor$guidSuffix.xml"
$report = Join-Path $OutDir "report-building-$Editor$guidSuffix.txt"
$logPath = Join-Path $OutDir "building-$Editor$guidSuffix-log.txt"
Remove-Item $export, $report, $logPath -ErrorAction SilentlyContinue
$argList = @('--editor', $Editor, '--auto-save', $export, '--dump-report', $report, '--auto-close-ms', "$AutoCloseMs")
if ($Guid -ne "") { $argList += @('--guid', $Guid) }
$proc = Start-Process -FilePath $Exe -ArgumentList $argList -PassThru
$pidInt = [uint32]$proc.Id
$log = New-Object System.Collections.Generic.List[string]
function Log($s) { Write-Output $s; $log.Add($s) }
function Ctrl([int]$id) { return [B]::ChildById($main, $id) }
function TopBySize([int]$w, [int]$h) {
  foreach ($top in [B]::TopWindows($pidInt)) {
    if ([B]::Class($top) -ne "ModToolNativeGui") { continue }
    $r = New-Object B+RECT
    [B]::GetWindowRect($top, [ref]$r) | Out-Null
    if (([int]($r.Right - $r.Left)) -eq $w -and ([int]($r.Bottom - $r.Top)) -eq $h) { return $top }
  }
  return [IntPtr]::Zero
}
$deadline = (Get-Date).AddSeconds(40)
while ((Get-Date) -lt $deadline) {
  $cands = [B]::TopWindows($pidInt) | Where-Object { [B]::Class($_) -eq "ModToolNativeGui" -and [B]::Text($_) -eq "ModTool" }
  $main = $cands | Select-Object -First 1
  if ($main -ne $null -and $main -ne [IntPtr]::Zero) {
    $g = [B]::Text((Ctrl 1027)); $gm = [B]::Text((Ctrl 1044))
    if (($g -match '^\d+$') -or ($gm -match '^\d+$')) { break }
  }
  Start-Sleep -Milliseconds 400
}
if ($main -eq $null -or $main -eq [IntPtr]::Zero) { Write-Output "MAIN_NOT_FOUND"; exit 2 }
if ($Editor -eq "farm") {
  $ids = @{ guid=1027; name=1029; desc=1022; amount1=1086; output=1038; terrain=1115; moderate=1046; colony=1047; arctic=1048; africa=1049; boost=1158; extras_btn=1113; export=1266; num_modules=1062; electricity=1159; heat=1160; mainfac=1084; cuttree=1063; radius=1056 }
  $expectedGuid = if ($Guid -ne "") { $Guid } else { "1010262" }
} else {
  $ids = @{ guid=1044; name=1046; desc=1039; amount1=1248; inputmax1=1254; output=1250; terrain=1093; moderate=1057; colony=1058; arctic=1059; africa=1060; boost=1136; extras_btn=1091; export=1246; rail=1142; mainfac=1062; workarea=1053; cycle=1252; inputguid1=1266; fertility=1092 }
  $expectedGuid = if ($Guid -ne "") { $Guid } else { "1010280" }
}
Start-Sleep -Milliseconds 800
Log ("BOUND guid=" + [B]::Text((Ctrl $ids.guid)) + " name=" + [B]::Text((Ctrl $ids.name)) + " desc=" + [B]::Text((Ctrl $ids.desc)) + " expected=$expectedGuid")
if ($Editor -eq "farm") {
  Log ("BASELINE amount1=" + [B]::Text((Ctrl $ids.amount1)) + " output=" + [B]::Text((Ctrl $ids.output)) + " terrain_index=" + [B]::ComboSel((Ctrl $ids.terrain)) + " regions=[" + [B]::Check((Ctrl $ids.moderate)) + "," + [B]::Check((Ctrl $ids.colony)) + "," + [B]::Check((Ctrl $ids.arctic)) + "," + [B]::Check((Ctrl $ids.africa)) + "] boost=" + [B]::Check((Ctrl $ids.boost)) + " num_modules=" + [B]::Text((Ctrl $ids.num_modules)) + " modules_branch_visible=" + [B]::IsWindowVisible((Ctrl $ids.num_modules)) + " radius_visible=" + [B]::IsWindowVisible((Ctrl $ids.radius)))
} else {
  Log ("BASELINE input_amount1='" + [B]::Text((Ctrl $ids.amount1)) + "' input_max1='" + [B]::Text((Ctrl $ids.inputmax1)) + "' input_guid1='" + [B]::Text((Ctrl $ids.inputguid1)) + "' output=" + [B]::Text((Ctrl $ids.output)) + " cycle=" + [B]::Text((Ctrl $ids.cycle)) + " work_area_index=" + [B]::ComboSel((Ctrl $ids.workarea)) + " rail=" + [B]::Check((Ctrl $ids.rail)) + " main_factory=" + [B]::Check((Ctrl $ids.mainfac)) + " regions=[" + [B]::Check((Ctrl $ids.moderate)) + "," + [B]::Check((Ctrl $ids.colony)) + "," + [B]::Check((Ctrl $ids.arctic)) + "," + [B]::Check((Ctrl $ids.africa)) + "] boost=" + [B]::Check((Ctrl $ids.boost)) + " irrigation_enabled=" + [B]::IsWindowEnabled((Ctrl 1140)))
}
$extras = TopBySize 362 372
function ECtrl([int]$id) { return [B]::ChildById($extras, $id) }
Log ("EXTRAS_HWND=" + $extras + " visible=" + [B]::IsWindowVisible($extras))
Log ("EXTRAS_TABS items=" + [B]::ItemCount((ECtrl 1010)) + " fire_visible=" + [B]::IsWindowVisible((ECtrl 1020)) + " riot_visible=" + [B]::IsWindowVisible((ECtrl 1032)) + " illness_max_visible=" + [B]::IsWindowVisible((ECtrl 1058)))

# ---- edit name / amounts / combos / checkboxes ----
if ($Editor -eq "farm") {
  [B]::EditSet($main, (Ctrl $ids.name), "Scripted Grain Farm")
  [B]::EditSet($main, (Ctrl $ids.desc), "Scripted description for the Farm editor.")
  [B]::EditSet($main, (Ctrl $ids.amount1), "777")
  [B]::EditSet($main, (Ctrl $ids.output), "3")
  [B]::EditSet($main, (Ctrl $ids.num_modules), "200")
  [B]::ComboSelect($main, (Ctrl $ids.terrain), 1)
  [B]::Click((Ctrl $ids.moderate)); Start-Sleep -Milliseconds 250
  [B]::Click((Ctrl $ids.colony)); Start-Sleep -Milliseconds 250
  [B]::Click((Ctrl $ids.africa)); Start-Sleep -Milliseconds 250
  [B]::Click((Ctrl $ids.boost)); Start-Sleep -Milliseconds 250
  Log ("AFTER_EDITS name=" + [B]::Text((Ctrl $ids.name)) + " amount1=" + [B]::Text((Ctrl $ids.amount1)) + " output=" + [B]::Text((Ctrl $ids.output)) + " num_modules=" + [B]::Text((Ctrl $ids.num_modules)) + " terrain_index=" + [B]::ComboSel((Ctrl $ids.terrain)) + " regions=[" + [B]::Check((Ctrl $ids.moderate)) + "," + [B]::Check((Ctrl $ids.colony)) + "," + [B]::Check((Ctrl $ids.arctic)) + "," + [B]::Check((Ctrl $ids.africa)) + "] boost=" + [B]::Check((Ctrl $ids.boost)))
} else {
  $targetName = if ($Guid -ne "" -and $Guid -ne "1010280") { "Scripted Coal Mine" } else { "Scripted Concrete Factory" }
  $hasInputs = ([B]::Text((Ctrl $ids.amount1)) -ne "")
  [B]::EditSet($main, (Ctrl $ids.name), $targetName)
  [B]::EditSet($main, (Ctrl $ids.desc), "Scripted description for the Factory editor.")
  if ($hasInputs) { [B]::EditSet($main, (Ctrl $ids.amount1), "7") }
  [B]::EditSet($main, (Ctrl $ids.cycle), "20")
  [B]::EditSet($main, (Ctrl $ids.output), "3")
  [B]::ComboSelect($main, (Ctrl $ids.workarea), 3)
  [B]::Click((Ctrl $ids.rail)); Start-Sleep -Milliseconds 250
  [B]::Click((Ctrl $ids.mainfac)); Start-Sleep -Milliseconds 250
  [B]::Click((Ctrl $ids.colony)); Start-Sleep -Milliseconds 250
  [B]::Click((Ctrl $ids.arctic)); Start-Sleep -Milliseconds 250
  [B]::Click((Ctrl $ids.boost)); Start-Sleep -Milliseconds 250
  Log ("AFTER_EDITS name=" + [B]::Text((Ctrl $ids.name)) + " has_inputs=" + $hasInputs + " input_amount1=" + [B]::Text((Ctrl $ids.amount1)) + " output=" + [B]::Text((Ctrl $ids.output)) + " cycle=" + [B]::Text((Ctrl $ids.cycle)) + " work_area_index=" + [B]::ComboSel((Ctrl $ids.workarea)) + " rail=" + [B]::Check((Ctrl $ids.rail)) + " main_factory=" + [B]::Check((Ctrl $ids.mainfac)) + " regions=[" + [B]::Check((Ctrl $ids.moderate)) + "," + [B]::Check((Ctrl $ids.colony)) + "," + [B]::Check((Ctrl $ids.arctic)) + "," + [B]::Check((Ctrl $ids.africa)) + "] boost=" + [B]::Check((Ctrl $ids.boost)))
}

# ---- open the Extras window, switch pages, edit incident inputs ----
[B]::Click((Ctrl $ids.extras_btn)); Start-Sleep -Milliseconds 800
Log ("AFTER_EXTRAS_CLICK visible=" + [B]::IsWindowVisible($extras) + " fire_visible=" + [B]::IsWindowVisible((ECtrl 1020)) + " riot_visible=" + [B]::IsWindowVisible((ECtrl 1032)) + " illness_max_visible=" + [B]::IsWindowVisible((ECtrl 1058)))
[B]::TabClick((ECtrl 1010), 74, 12); Start-Sleep -Milliseconds 900  # Riot tab item (item rects: 2..50 Fire, 50..98 Riot, 98..169 Explosion, 169..223 Illness)
Log ("AFTER_TAB1 sel=" + [B]::TabSel((ECtrl 1010)) + " alive=" + (-not $proc.HasExited) + " riot_visible=" + [B]::IsWindowVisible((ECtrl 1032)) + " fire_visible=" + [B]::IsWindowVisible((ECtrl 1020)) + " illness_max_visible=" + [B]::IsWindowVisible((ECtrl 1058)))
[B]::TabClick((ECtrl 1010), 196, 12); Start-Sleep -Milliseconds 900  # Illness tab
Log ("AFTER_TAB3 sel=" + [B]::TabSel((ECtrl 1010)) + " alive=" + (-not $proc.HasExited) + " illness_max_visible=" + [B]::IsWindowVisible((ECtrl 1058)) + " riot_visible=" + [B]::IsWindowVisible((ECtrl 1032)) + " fire_visible=" + [B]::IsWindowVisible((ECtrl 1020)))
[B]::EditSet($extras, (ECtrl 1058), "0.33")
[B]::TabClick((ECtrl 1010), 133, 12); Start-Sleep -Milliseconds 900  # Explosion tab
Log ("AFTER_TAB2 sel=" + [B]::TabSel((ECtrl 1010)) + " alive=" + (-not $proc.HasExited) + " explosion_visible=" + [B]::IsWindowVisible((ECtrl 1047)) + " illness_max_visible=" + [B]::IsWindowVisible((ECtrl 1058)))
[B]::EditSet($extras, (ECtrl 1047), "0.25")
Log ("INCIDENT_INPUTS illness_max=" + [B]::Text((ECtrl 1058)) + " explosion_base=" + [B]::Text((ECtrl 1047)))
[B]::Click((ECtrl 1012)); Start-Sleep -Milliseconds 700
Log ("AFTER_CLOSE_EXTRAS visible=" + [B]::IsWindowVisible($extras))

# ---- Save As (test helper target: --auto-save) ----
[B]::Click((Ctrl $ids.export))
$exportDeadline = (Get-Date).AddSeconds(8)
while ((Get-Date) -lt $exportDeadline -and -not (Test-Path $export)) { Start-Sleep -Milliseconds 200 }
if (Test-Path $export) {
  $size = (Get-Item $export).Length
  Log ("EXPORTED path=$export size=$size")
} else {
  Log "EXPORT_MISSING"
}
Start-Sleep -Milliseconds 800
Log ("FINAL main_visible=" + [B]::IsWindowVisible($main) + " extras_visible=" + [B]::IsWindowVisible($extras))
[B]::PostMessage($main, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
$proc.WaitForExit(12000) | Out-Null
if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force; Log "FORCED_KILL" } else { Log ("EXIT_CODE=" + $proc.ExitCode) }
$log | Set-Content -Path $logPath -Encoding UTF8
