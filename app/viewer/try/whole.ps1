# whole.ps1 APP PROJECT [-Hand] : a page in the real app, off screen. APP is the folder with the finished app. With
# -Hand it is the one of `whole.dart`, and says where it tapped. Without it, it is the program that people get, and
# the same places are clicked with messages to its window.
param($App, $Project, [switch] $Hand)
. "$PSScriptRoot\look.ps1"
$here = "$env:LOCALAPPDATA\cakra-win\flutter-viewer"; $out = "$here\out\whole"; $null = New-Item -ItemType Directory -Force $out
$env:APP_AWAY = '1'; $env:CAKRAWALA_HOME = "$here\home"; $env:APP_DO = "$out\do.txt"; $env:APP_SAYS = "$out\says.txt"
$taps = "$out\taps.txt"
$front = [V]::GetForegroundWindow()
function Start-App { Remove-Item $env:APP_DO, $env:APP_SAYS -ErrorAction SilentlyContinue; $script:app = Start-Process "$App\cakrawala-app.exe" -ArgumentList "`"$Project`"" -PassThru
  for ($i = 0; $i -lt 200 -and -not ($script:top = [V]::Top($app.Id)).ToInt64(); $i++) { Start-Sleep -Milliseconds 50 } }
function Ask($line) { $before = @(Get-Content $env:APP_SAYS -ErrorAction SilentlyContinue).Count; Add-Content $env:APP_DO $line; for ($i = 0; $i -lt 200; $i++) { $all = @(Get-Content $env:APP_SAYS -ErrorAction SilentlyContinue); if ($all.Count -gt $before) { return $all[-1] }; Start-Sleep -Milliseconds 50 }; "NEVER: $line" }
function Tap($words) {
  if ($Hand) { $said = Ask "tap $words"; if ($said -match 'at (-?\d+) (-?\d+)$') { Add-Content $taps "$words=$($matches[1]) $($matches[2])" }; return $said }
  $x, $y = ((Get-Content $taps | ? { $_ -like "$words=*" } | Select-Object -First 1) -split '=')[1] -split ' '; $to = [V]::FindWindowEx($top, [IntPtr]::Zero, 'FLUTTERVIEW', [NullString]::Value)
  foreach ($m in 0x200, 0x201, 0x202) { $null = [V]::PostMessage($to, $m, [IntPtr][int]($m -eq 0x201), [IntPtr]([int]$y * 65536 + [int]$x)); Start-Sleep -Milliseconds 40 }; "clicked $words at $x $y" }
function Until-Page { $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.ElapsedMilliseconds -lt 25000) { if ([V]::Say($top) -match '^frame -?\d') { return "the page shows after $($t.ElapsedMilliseconds) ms" }; Start-Sleep -Milliseconds 50 }; "THE PAGE NEVER SHOWS: $([V]::Say($top))" }
function Say($what) { "$("$what".PadRight(26)) $([V]::Say($top))" }
function Resize($wide, $tall) { $null = [V]::SetWindowPos($top, [IntPtr]::Zero, 0, 0, $wide, $tall, 0x16); Start-Sleep -Milliseconds 900 }
function Until-Left { $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.ElapsedMilliseconds -lt 15000 -and (Left) -ne '0 processes, 0 boxes') { Start-Sleep -Milliseconds 100 }; "$(Left) after $($t.ElapsedMilliseconds) ms" }
