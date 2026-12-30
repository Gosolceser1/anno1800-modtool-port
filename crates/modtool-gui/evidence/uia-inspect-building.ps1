param(
  [string]$ProcessId = "",
  [string]$OutFile = "target/tmp/gui-win32/uia-building.tsv",
  [string]$BoundGuid = "1010262",
  [int]$WaitSeconds = 45
)
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$ErrorActionPreference = "Stop"
$AE = [System.Windows.Automation.AutomationElement]
$TS = [System.Windows.Automation.TreeScope]
$root = $AE::RootElement
$pidInt = if ($ProcessId -ne "") { [int]$ProcessId } else { 0 }

function AppWindows {
  $cond = New-Object System.Windows.Automation.PropertyCondition($AE::ProcessIdProperty, $pidInt)
  $wins = $root.FindAll($TS::Children, $cond)
  $result = @()
  foreach ($w in $wins) {
    if ($w.Current.ClassName -eq "ModToolNativeGui") { $result += $w }
  }
  return $result
}

$main = $null
$deadline = (Get-Date).AddSeconds($WaitSeconds)
while ((Get-Date) -lt $deadline) {
  foreach ($w in AppWindows) {
    $all = $w.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $all) {
      if ($el.Current.Name -eq $BoundGuid) { $main = $w; break }
    }
    if ($main -ne $null) { break }
  }
  if ($main -ne $null) { break }
  Start-Sleep -Milliseconds 400
}
if ($main -eq $null) { Write-Output "WINDOW_NOT_FOUND"; exit 2 }
$windows = AppWindows
Write-Output ("APP_WINDOWS=" + $windows.Count)
Write-Output ("BOUND_GUID=" + $BoundGuid)
$lines = New-Object System.Collections.Generic.List[string]
$lines.Add("window`tindex`tcontrol_type`tclass`tname`tautomation_id`tenabled`trect`tvalue")
$widx = 0
foreach ($w in $windows) {
  $wc = $w.Current
  $wr = $wc.BoundingRectangle
  Write-Output ("WINDOW[{0}] name='{1}' class={2} rect={3},{4},{5},{6}" -f $widx, $wc.Name, $wc.ClassName, [int]$wr.X, [int]$wr.Y, [int]$wr.Width, [int]$wr.Height)
  $all = $w.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
  $idx = 0
  foreach ($el in $all) {
    $c = $el.Current
    $rect = $c.BoundingRectangle
    $value = ""
    try {
      $vp = $el.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
      if ($vp -ne $null) { $value = $vp.Current.Value }
    } catch {}
    $name = ($c.Name -replace "`r?`n", " " -replace "`t", " ")
    $value = ($value -replace "`r?`n", " " -replace "`t", " ")
    $lines.Add(("{0}`t{1}`t{2}`t{3}`t{4}`t{5}`t{6}`t{7},{8},{9},{10}`t{11}" -f $widx,$idx,$c.ControlType.ProgrammaticName,$c.ClassName,$name,$c.AutomationId,$c.IsEnabled,[int]$rect.X,[int]$rect.Y,[int]$rect.Width,[int]$rect.Height,$value))
    $idx++
  }
  Write-Output ("WINDOW[{0}] descendants={1}" -f $widx, $idx)
  $widx++
}
$lines | Set-Content -Path $OutFile -Encoding UTF8
Write-Output ("OUT=" + $OutFile)
