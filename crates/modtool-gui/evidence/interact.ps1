param(
  [string]$Exe = "target/debug/modtool-gui.exe",
  [string]$OutDir = "target/tmp/gui-win32",
  [int]$AutoCloseMs = 70000
)
$ErrorActionPreference = "Stop"
Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class W {
  public delegate bool EnumProc(IntPtr hwnd, IntPtr lparam);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
  public struct LVITEMW {
    public uint mask; public int iItem; public int iSubItem; public uint state; public uint stateMask;
    public IntPtr pszText; public int cchTextMax; public int iImage; public IntPtr lParam;
    public int iIndent; public int iGroupId; public uint cColumns; public IntPtr puColumns; public IntPtr piColFmt; public int iGroup;
  }
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lp);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr parent, EnumProc cb, IntPtr lp);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder sb, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder sb, int n);
  [DllImport("user32.dll")] public static extern int GetDlgCtrlID(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageW")] public static extern IntPtr SendMessageText(IntPtr h, uint msg, IntPtr w, string l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageW")] public static extern IntPtr SendMessageLV(IntPtr h, uint msg, IntPtr w, ref LVITEMW l);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetParent(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, EntryPoint="SendMessageW")] public static extern IntPtr SendMessageGetText(IntPtr h, uint msg, IntPtr w, StringBuilder l);
  public static string Text(IntPtr h) {
    if (Class(h) == "Edit" || Class(h) == "ComboBox") {
      var sb = new StringBuilder(2048);
      SendMessageGetText(h, 0x000D, (IntPtr)2048, sb);
      return sb.ToString();
    }
    var sb2 = new StringBuilder(2048); GetWindowText(h, sb2, sb2.Capacity); return sb2.ToString();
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
  public static IntPtr ChildByText(IntPtr parent, string text, string cls) {
    foreach (var c in Children(parent)) { if (Text(c) == text && Class(c) == cls) return c; }
    return IntPtr.Zero;
  }
  public static void Click(IntPtr h) { PostMessage(h, 0x00F5, IntPtr.Zero, IntPtr.Zero); }
  public static void SetText(IntPtr h, string s) { SendMessageText(h, 0x000C, IntPtr.Zero, s); }
  public static void ReplaceText(IntPtr h, string s) {
    SendMessage(h, 0x00B1, (IntPtr)0, (IntPtr)(-1));
    SendMessageText(h, 0x00C2, (IntPtr)1, s);
  }
  public static int Check(IntPtr h) { return (int)SendMessage(h, 0x00F0, IntPtr.Zero, IntPtr.Zero); }
  public static int ListCount(IntPtr h) { return (int)SendMessage(h, 0x1004, IntPtr.Zero, IntPtr.Zero); }
  public static string ListItem(IntPtr h, int row, int col) {
    IntPtr buf = Marshal.AllocHGlobal(2048);
    try {
      for (int i = 0; i < 2048; i++) Marshal.WriteByte(buf, i, 0);
      var item = new LVITEMW(); item.iSubItem = col; item.pszText = buf; item.cchTextMax = 1024;
      SendMessageLV(h, 0x1073, (IntPtr)row, ref item);
      return Marshal.PtrToStringUni(buf) ?? "";
    } finally { Marshal.FreeHGlobal(buf); }
  }
  public static string ComboText(IntPtr h) {
    int idx = (int)SendMessage(h, 0x0147, IntPtr.Zero, IntPtr.Zero);
    var sb = new StringBuilder(1024);
    SendMessageText(h, 0x0148, (IntPtr)idx, sb.ToString());
    return sb.ToString();
  }
}
'@
$main = [IntPtr]::Zero
$proc = Start-Process -FilePath $Exe -ArgumentList '--auto-close-ms',"$AutoCloseMs",'--dump-report',"$OutDir/report-interact.txt" -PassThru
$pidInt = [uint32]$proc.Id
Write-Output "pid=$pidInt"
function Get-MainWindow {
  $cands = [W]::TopWindows($pidInt) | Where-Object { [W]::Text($_) -eq "ModTool" -and [W]::Class($_) -eq "ModToolNativeGui" }
  return ($cands | Select-Object -First 1)
}
$deadline = (Get-Date).AddSeconds(90)
while ((Get-Date) -lt $deadline) {
  $main = Get-MainWindow
  if ($main -ne $null -and $main -ne [IntPtr]::Zero) {
    $g = [W]::ChildById($main, 1149)
    $nm = [W]::ChildById($main, 1151)
    $lv = [W]::ChildById($main, 1050)
    if ($g -ne [IntPtr]::Zero -and [W]::Text($g) -eq "1010253" -and [W]::Text($nm) -eq "Cotton" -and [W]::ListCount($lv) -eq 6) { break }
  }
  Start-Sleep -Milliseconds 400
}
if ($main -eq $null -or $main -eq [IntPtr]::Zero) { Write-Output "MAIN_NOT_FOUND"; exit 2 }
$log = New-Object System.Collections.Generic.List[string]
function Log($s) { Write-Output $s; $log.Add($s) }
function Ctrl([int]$id) { return [W]::ChildById($main, $id) }
function Wait-TopWindow([int]$w, [int]$h, [int]$timeoutMs = 10000) {
  $end = (Get-Date).AddMilliseconds($timeoutMs)
  while ((Get-Date) -lt $end) {
    foreach ($top in [W]::TopWindows($pidInt)) {
      if ([W]::Class($top) -ne "ModToolNativeGui") { continue }
      if (-not [W]::IsWindowVisible($top)) { continue }
      $r = New-Object W+RECT
      [W]::GetWindowRect($top, [ref]$r) | Out-Null
      $ww = [int]($r.Right - $r.Left)
      $hh = [int]($r.Bottom - $r.Top)
      if ($ww -eq $w -and $hh -eq $h) { return $top }
    }
    Start-Sleep -Milliseconds 150
  }
  return [IntPtr]::Zero
}
Log ("BOUND guid=" + [W]::Text((Ctrl 1149)) + " name=" + [W]::Text((Ctrl 1151)) + " price=" + [W]::Text((Ctrl 1185)) + " desc=" + [W]::Text((Ctrl 1144)))
Log ("BASELINE controls: cat=" + [W]::Text((Ctrl 1183)) + " civ=" + [W]::Text((Ctrl 1187)) + " storage=" + [W]::Text((Ctrl 1189)) + " template=" + [W]::Text((Ctrl 1142)) + " list_rows=" + [W]::ListCount((Ctrl 1050)))
Log ("BASELINE checks: moderate=" + [W]::Check((Ctrl 1193)) + " colony=" + [W]::Check((Ctrl 1194)) + " arctic=" + [W]::Check((Ctrl 1195)) + " africa=" + [W]::Check((Ctrl 1196)) + " rail=" + [W]::Check((Ctrl 1203)) + " street=" + [W]::Check((Ctrl 1206)) + " trigger_true=" + [W]::Check((Ctrl 1021)))

# ---- 1. Import through QuickLoad ----
Log ("IMPORT_BUTTON_HWND=" + (Ctrl 1114) + " enabled=" + [W]::IsWindowEnabled((Ctrl 1114)) + " visible=" + [W]::IsWindowVisible((Ctrl 1114)))
[W]::Click((Ctrl 1114))
Start-Sleep -Milliseconds 1200
Log ("AFTER_IMPORT_CLICK main_enabled=" + [W]::IsWindowEnabled($main))
foreach ($top in [W]::TopWindows($pidInt)) {
  $rr = New-Object W+RECT
  [W]::GetWindowRect($top, [ref]$rr) | Out-Null
  $rq = $rr.Right - $rr.Left; $rqq = $rr.Bottom - $rr.Top
  Log ("TOP2 class=" + [W]::Class($top) + " text='" + [W]::Text($top) + "' size=" + $rq + "x" + $rqq + " visible=" + [W]::IsWindowVisible($top))
}
$ql = Wait-TopWindow 780 640 12000
if ($ql -eq [IntPtr]::Zero) { Log "QUICKLOAD_NOT_OPEN"; exit 3 }
Log ("QUICKLOAD_OPEN hwnd=" + $ql + " title='" + [W]::Text($ql) + "'")
$qlChildren = [W]::Children($ql)
Log ("QUICKLOAD_CHILD_COUNT=" + $qlChildren.Count)
$qlList = $qlChildren | Where-Object { [W]::Class($_) -eq "SysListView32" } | Select-Object -First 1
Log ("QUICKLOAD list_rows=" + [W]::ListCount($qlList))
$qlTexts = ($qlChildren | ForEach-Object { [W]::Text($_) } | Where-Object { $_ -ne "" }) -join " / "
Log ("QUICKLOAD texts: " + $qlTexts)
# click OK
$qlOk = $qlChildren | Where-Object { [W]::Class($_) -eq "Button" -and [W]::Text($_) -eq "OK" } | Select-Object -First 1
[W]::Click($qlOk)
Start-Sleep -Milliseconds 300
$endWait = (Get-Date).AddSeconds(20)
while ((Get-Date) -lt $endWait) {
  $gNow = [W]::Text((Ctrl 1149)); $nNow = [W]::Text((Ctrl 1151)); $pNow = [W]::Text((Ctrl 1185))
  if ([W]::IsWindowEnabled($main) -and $gNow -ne "" -and $gNow -ne "1010253" -and $nNow -ne "") { break }
  Start-Sleep -Milliseconds 250
}
Start-Sleep -Milliseconds 400
Log ("AFTER_IMPORT guid=" + [W]::Text((Ctrl 1149)) + " name=" + [W]::Text((Ctrl 1151)) + " price=" + [W]::Text((Ctrl 1185)) + " main_enabled=" + [W]::IsWindowEnabled($main))
Log ("AFTER_IMPORT checks: moderate=" + [W]::Check((Ctrl 1193)) + " colony=" + [W]::Check((Ctrl 1194)) + " arctic=" + [W]::Check((Ctrl 1195)) + " africa=" + [W]::Check((Ctrl 1196)) + " rail=" + [W]::Check((Ctrl 1203)) + " list_rows=" + [W]::ListCount((Ctrl 1050)))

# ---- 2. QuickLoad local search + cancel ----
[W]::Click((Ctrl 1114))
$ql = Wait-TopWindow 780 640 12000
if ($ql -eq [IntPtr]::Zero) { Log "QUICKLOAD2_NOT_OPEN"; exit 3 }
$qlChildren = [W]::Children($ql)
$qlList = $qlChildren | Where-Object { [W]::Class($_) -eq "SysListView32" } | Select-Object -First 1
$qlEdit = $qlChildren | Where-Object { [W]::Class($_) -eq "Edit" } | Select-Object -First 1
$qlCount = $qlChildren | Where-Object { [W]::Class($_) -eq "Button" -and [W]::Text($_) -like "*Objects*" } | Select-Object -First 1
Log ("QUICKLOAD2 initial rows=" + [W]::ListCount($qlList) + " count='" + [W]::Text($qlCount) + "'")
[W]::ReplaceText($qlEdit, "Advanced")
Start-Sleep -Milliseconds 700
$qlCount = $qlChildren | Where-Object { [W]::Class($_) -eq "Button" -and [W]::Text($_) -like "*Objects*" } | Select-Object -First 1
Log ("QUICKLOAD2 search=Advanced rows=" + [W]::ListCount($qlList) + " count='" + [W]::Text($qlCount) + "'")
$qlCancel = $qlChildren | Where-Object { [W]::Class($_) -eq "Button" -and [W]::Text($_) -eq "Cancel" } | Select-Object -First 1
[W]::Click($qlCancel)
Start-Sleep -Milliseconds 800
Log ("AFTER_CANCEL guid=" + [W]::Text((Ctrl 1149)))

# ---- 3. Edits + Clone ----
$price = Ctrl 1185
[W]::ReplaceText($price, "77")
Start-Sleep -Milliseconds 300
[W]::Click((Ctrl 1193))   # $CMODERATE
Start-Sleep -Milliseconds 600
Log ("AFTER_MODERATE_CLICK check=" + [W]::Check((Ctrl 1193)))
[W]::Click((Ctrl 1203))   # $CLOGRAIL
Start-Sleep -Milliseconds 500
$cat = Ctrl 1183
$oldCatText = [W]::Text($cat)
[W]::SendMessage($cat, 0x014E, [IntPtr]1, [IntPtr]::Zero) | Out-Null
[W]::SendMessage($main, 0x0111, [IntPtr]((1 -shl 16) -bor 1183), $cat) | Out-Null
Start-Sleep -Milliseconds 300
Start-Sleep -Milliseconds 400
Log ("EDITED price=" + [W]::Text($price) + " cat='" + $oldCatText + "'->'" + [W]::Text($cat) + "' moderate=" + [W]::Check((Ctrl 1193)) + " rail=" + [W]::Check((Ctrl 1203)))
[W]::Click((Ctrl 1145))   # Clone
$prompt = Wait-TopWindow 300 110 8000
if ($prompt -eq [IntPtr]::Zero) { Log "PROMPT_NOT_OPEN" } else {
  $pChildren = [W]::Children($prompt)
  $pTexts = ($pChildren | ForEach-Object { [W]::Text($_) } | Where-Object { $_ -ne "" }) -join " / "
  Log ("PROMPT_OPEN controls: " + $pTexts)
  $pEdit = $pChildren | Where-Object { [W]::Class($_) -eq "Edit" } | Select-Object -First 1
  $pOk = $pChildren | Where-Object { [W]::Class($_) -eq "Button" -and [W]::Text($_) -eq "OK" } | Select-Object -First 1
  [W]::SetText($pEdit, "Cloned Cotton")
  Start-Sleep -Milliseconds 200
  [W]::Click($pOk)
  $endWait = (Get-Date).AddSeconds(12)
  while ((Get-Date) -lt $endWait) {
    if ([W]::IsWindowEnabled($main) -and [W]::Text((Ctrl 1151)) -eq "Cloned Cotton") { break }
    Start-Sleep -Milliseconds 200
  }
  Start-Sleep -Milliseconds 300
  Log ("AFTER_CLONE guid=" + [W]::Text((Ctrl 1149)) + " name=" + [W]::Text((Ctrl 1151)) + " main_enabled=" + [W]::IsWindowEnabled($main))
}

# ---- 4. Warehouse Add through QuickLoad (mode 1) ----
$rowsBefore = [W]::ListCount((Ctrl 1050))
[W]::Click((Ctrl 1051))   # $BTADDPRODUCTLIST
$ql = Wait-TopWindow 780 640 10000
if ($ql -eq [IntPtr]::Zero) { Log "QL_ADD_NOT_OPEN" } else {
  $qlChildren = [W]::Children($ql)
  $qlList = $qlChildren | Where-Object { [W]::Class($_) -eq "SysListView32" } | Select-Object -First 1
  Log ("QL_ADD rows=" + [W]::ListCount($qlList))
  $qlOk = $qlChildren | Where-Object { [W]::Class($_) -eq "Button" -and [W]::Text($_) -eq "OK" } | Select-Object -First 1
  [W]::Click($qlOk)
  Start-Sleep -Milliseconds 900
  Log ("AFTER_ADD rows=" + $rowsBefore + "->" + [W]::ListCount((Ctrl 1050)))
}
$log | Set-Content -Path "$OutDir/interact-log.txt" -Encoding UTF8
# Wait for auto close / report
if (-not $proc.WaitForExit(($AutoCloseMs + 20000))) { $proc.Kill(); Log "TIMEOUT_KILL" }
if (Test-Path "$OutDir/report-interact.txt") {
  Select-String -Path "$OutDir/report-interact.txt" -Pattern '^guid:|^name:|^price:|^category_guid:|^regions:|^production_regions:|^logistics:|^warehouse_rows:|^ctrl \$IGUID|^ctrl \$INAME|^ctrl \$IPRICE|^ctrl checked|^warehouse_row\[5\]|^warehouse_row\[6\]' | ForEach-Object { $_.Line }
}
