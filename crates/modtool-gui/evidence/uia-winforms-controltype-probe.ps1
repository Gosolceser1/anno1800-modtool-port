Add-Type -AssemblyName System.Windows.Forms
$f = New-Object System.Windows.Forms.Form
$f.Text = "UiaProbeWindow"
$f.Width = 400; $f.Height = 300
$b = New-Object System.Windows.Forms.Button
$b.Text = "ProbeButton"; $b.Left = 10; $b.Top = 10; $b.Width = 100
$e = New-Object System.Windows.Forms.TextBox
$e.Text = "hello"; $e.Left = 10; $e.Top = 50; $e.Width = 200
$c = New-Object System.Windows.Forms.CheckBox
$c.Text = "ProbeCheck"; $c.Left = 10; $c.Top = 90
$f.Controls.Add($b); $f.Controls.Add($e); $f.Controls.Add($c)
Add-Type -AssemblyName UIAutomationClient
$timer = New-Object System.Windows.Forms.Timer
$timer.Interval = 8000
$timer.Add_Tick({ $f.Close() })
$timer.Start()
[System.Windows.Forms.Application]::Run($f)
