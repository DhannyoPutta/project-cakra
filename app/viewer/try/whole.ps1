# whole.ps1 APP PROJECT [-Hand] [-One] : a page in the real app, off screen. APP is the folder with the finished app. With
# -Hand it is the one of `whole.dart`, and says where it tapped. Without it, it is the program that people get, and
# the same places are clicked with messages to its window. With -One it only
# opens one page and closes it, for the first try after a change. `bash app.sh page [-Hand] [-One]` starts it.
param($App, $Project, [switch] $Hand, [switch] $One)
. "$PSScriptRoot\look.ps1"
$here = "$env:LOCALAPPDATA\cakra-win\flutter-viewer"; $out = "$here\out\whole"; $null = New-Item -ItemType Directory -Force $out
$env:APP_AWAY = '1'; $env:CAKRAWALA_HOME = "$here\home"; $env:APP_DO = "$out\do.txt"; $env:APP_SAYS = "$out\says.txt"
$taps = "$out\taps.txt"
$ErrorActionPreference = 'Stop'; $since = Get-Date; $front = 0  # how often our window was the one in front
function Start-App { Remove-Item $env:APP_DO, $env:APP_SAYS -ErrorAction SilentlyContinue; $script:run = Start-Process "$App\cakrawala-app.exe" -ArgumentList "`"$Project`"" -PassThru
  for ($i = 0; $i -lt 200 -and -not ($script:top = [V]::Top($run.Id)).ToInt64(); $i++) { Start-Sleep -Milliseconds 50 }
  if (-not $top.ToInt64()) { throw 'the app has no window' } }
function Ask($line) { $before = @(Get-Content $env:APP_SAYS -ErrorAction SilentlyContinue).Count; Add-Content $env:APP_DO $line; for ($i = 0; $i -lt 200; $i++) { $all = @(Get-Content $env:APP_SAYS -ErrorAction SilentlyContinue); if ($all.Count -gt $before) { return $all[-1] }; Start-Sleep -Milliseconds 50 }; "NEVER: $line" }
function Tap($words) {
  if ($Hand) { $said = Ask "tap $words"; if ($said -match 'at (-?\d+) (-?\d+)$') { Add-Content $taps "$words=$($matches[1]) $($matches[2])" }; return $said }
  $x, $y = ((Get-Content $taps | ? { $_ -like "$words=*" } | Select-Object -First 1) -split '=')[1] -split ' '; $to = [V]::FindWindowEx($top, [IntPtr]::Zero, 'FLUTTERVIEW', [NullString]::Value)
  foreach ($m in 0x200, 0x201, 0x202) { $null = [V]::PostMessage($to, $m, [IntPtr][int]($m -eq 0x201), [IntPtr]([int]$y * 65536 + [int]$x)); Start-Sleep -Milliseconds 40 }; "clicked $words at $x $y" }
function Until-Page { $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.ElapsedMilliseconds -lt 25000) { if ([V]::Say($top) -match '^frame -?\d') { Hold; return "the page shows after $($t.ElapsedMilliseconds) ms" }; Start-Sleep -Milliseconds 50 }; "THE PAGE NEVER SHOWS: $([V]::Say($top))" }
function Say($what) { if ([V]::GetForegroundWindow() -eq $top) { $script:front++ }; "$("$what".PadRight(26)) $([V]::Say($top))" }
function Resize($wide, $tall) { $null = [V]::SetWindowPos($top, [IntPtr]::Zero, 0, 0, $wide, $tall, 0x16); Start-Sleep -Milliseconds 900 }
function Until-Left { $t = [Diagnostics.Stopwatch]::StartNew(); while ($t.ElapsedMilliseconds -lt 15000 -and (Left) -ne '0 processes, 0 boxes') { Start-Sleep -Milliseconds 100 }; "$(Left) after $($t.ElapsedMilliseconds) ms" }
function Boxes { @(Get-ChildItem "$env:LOCALAPPDATA\Packages" -Filter 'cakrawala.page.*' | % Name) }
function Names { @(Get-ChildItem 'HKCU:\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppContainer\Mappings' -ErrorAction SilentlyContinue | ? { "$($_.GetValue('Moniker'))" -like 'cakrawala.page.*' }).Count }
function Close-App { $null = [V]::PostMessage($top, 0x10, [IntPtr]::Zero, [IntPtr]::Zero); $run.WaitForExit(15000) }
if ((Left) -ne '0 processes, 0 boxes') { "somebody else's page is open: $(Left)"; exit 1 }
if ($One) { Start-App; Until-Page; Start-Sleep 4; Say 'one page'; "open: $(Left)"; "closed: $(Close-App); $(Until-Left)"; "times our window was in front: $front"; Judge $since; exit }
if ($Hand) { Remove-Item $taps -ErrorAction SilentlyContinue }

Start-App; Until-Page; Start-Sleep -Milliseconds 1500; Say 'as it opens'
Resize 1200 700; Say '1200 x 700'; Resize 1000 640; Say '1000 x 640'; Resize 1200 700; Say '1200 x 700 again'
if ($Hand) { foreach ($by in 20, 100, -200) { $null = Ask "wheel $by ShownPage"; Start-Sleep -Milliseconds 400; Say "wheel by $by" } }
Tap 'Move Result'; Start-Sleep -Milliseconds 600; Say 'a menu over it'; Tap 'Board'; Start-Sleep -Milliseconds 600; Say 'the menu closed'
Tap 'How the board looks'; Start-Sleep -Milliseconds 600; Say 'a menu beside it'; Tap 'Board'; Start-Sleep -Milliseconds 600; Say 'that menu closed'
Tap 'Code'; Start-Sleep -Milliseconds 900; Say 'another tab'; "$(Left)"; Tap 'Result'; Until-Page
"open: $(Left)"; "CLOSED with the page open: $(Close-App); $(Until-Left)"

Start-App; Until-Page; Stop-Process -Id $run.Id -Force; "KILLED with the page open: $(Until-Left)"

# The app and both halves of the viewer end at once, so nobody is there to clear up.
Start-App; Until-Page; $all = @($run.Id) + @(& $mine | % ProcessId); Stop-Process -Id $all -Force -ErrorAction SilentlyContinue; Start-Sleep 2
$old = Boxes; "ALL KILLED at once: $(Left)"
Start-App; Until-Page; Start-Sleep 2; $now = Boxes; "at the next start: $(@($old | ? { $now -contains $_ }).Count) of $(@($old).Count) old boxes, $(@($now).Count) in all"
"closed: $(Close-App); $(Until-Left), $(Names) names in the registry"
"times our window was in front: $front"
Judge $since
