param(
  [string]$ProcessId = "",
  [string]$OutFile = "target/tmp/gui-win32/uia-controls.tsv",
  [int]$WaitSeconds = 60
)
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$ErrorActionPreference = "Stop"
$AE = [System.Windows.Automation.AutomationElement]
$TS = [System.Windows.Automation.TreeScope]
$root = $AE::RootElement
$pidInt = if ($ProcessId -ne "") { [int]$ProcessId } else { 0 }

function Find-AppWindow {
  $cond = New-Object System.Windows.Automation.PropertyCondition($AE::NameProperty, "ModTool")
  $wins = $root.FindAll($TS::Children, $cond)
  foreach ($w in $wins) {
    if ($pidInt -ne 0 -and $w.Current.ProcessId -ne $pidInt) { continue }
    return $w
  }
  return $null
}

$win = $null
$deadline = (Get-Date).AddSeconds($WaitSeconds)
while ((Get-Date) -lt $deadline) {
  $win = Find-AppWindow
  if ($win -ne $null) { break }
  Start-Sleep -Milliseconds 300
}
if ($win -eq $null) { Write-Output "WINDOW_NOT_FOUND"; exit 2 }

# Wait until the product GUID is bound (the GUID field is a button whose name is the GUID)
$bound = $false
while ((Get-Date) -lt $deadline) {
  $all = $win.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
  foreach ($el in $all) {
    if ($el.Current.Name -eq "1010253") { $bound = $true; break }
  }
  if ($bound) { break }
  Start-Sleep -Milliseconds 500
}
Write-Output "BOUND=$bound"
Write-Output ("WINDOW_NAME=" + $win.Current.Name)
Write-Output ("WINDOW_CLASS=" + $win.Current.ClassName)
Write-Output ("WINDOW_PID=" + $win.Current.ProcessId)
$r = $win.Current.BoundingRectangle
Write-Output ("WINDOW_RECT={0},{1},{2},{3}" -f [int]$r.X,[int]$r.Y,[int]$r.Width,[int]$r.Height)

$all = $win.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
$lines = New-Object System.Collections.Generic.List[string]
$lines.Add("index`tcontrol_type`tclass`tname`tautomation_id`tenabled`toffscreen`trect`tvalue")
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
  $lines.Add(("{0}`t{1}`t{2}`t{3}`t{4}`t{5}`t{6}`t{7},{8},{9},{10}`t{11}" -f $idx,$c.ControlType.ProgrammaticName,$c.ClassName,$name,$c.AutomationId,$c.IsEnabled,$c.IsOffscreen,[int]$rect.X,[int]$rect.Y,[int]$rect.Width,[int]$rect.Height,$value))
  $idx++
}
$lines | Set-Content -Path $OutFile -Encoding UTF8
Write-Output ("UIA_CONTROL_COUNT=" + $idx)
Write-Output ("OUT=" + $OutFile)
