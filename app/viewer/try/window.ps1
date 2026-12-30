# window.ps1 : starts the app of `app.dart` off screen and asks Windows after each step where the page is and who has the keyboard.
param([switch] $Kill)
. "$PSScriptRoot\look.ps1"
$here = "$env:LOCALAPPDATA\cakra-win\flutter-viewer"; $out = "$here\out\window"; Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue; $null = New-Item -ItemType Directory $out
node -e "import('file:///' + process.argv[1].replaceAll('\\','/')).then((m) => require('fs').writeFileSync(process.argv[2], m.plain))" "$here\viewer\try\pages.mjs" "$out\page.html"
$env:APP_AWAY = '1'; $since = Get-Date
$app = Start-Process "$here\whole\build\windows\x64\runner\Release\cakrawala-app.exe" -ArgumentList "`"$out`"" -PassThru
function Until($words) { for ($i = 0; $i -lt 400; $i++) { if ((Test-Path "$out\said.txt") -and (Get-Content "$out\said.txt" -Raw) -match $words) { return }; Start-Sleep -Milliseconds 50 }; "never: $words" }
function Step($name, $wait = 500) { if ($name) { $null = New-Item -ItemType File "$out\$name" }; Start-Sleep -Milliseconds $wait; "$("$name".PadRight(8)) $([V]::Say($top))" }
function Key($code) { $to = [V]::Focus($top); $null = [V]::PostMessage($to, 0x100, [IntPtr]$code, [IntPtr]1); $null = [V]::PostMessage($to, 0x101, [IntPtr]$code, [IntPtr]0xC0000001L) }
function Press { $h = [V]::FindWindowEx($top, [IntPtr]::Zero, 'CakrawalaPageFrame', [NullString]::Value); foreach ($one in 'CakrawalaPage', 'Chrome_WidgetWin_0', 'Chrome_WidgetWin_1', 'Chrome_RenderWidgetHostHWND') { $n = [V]::FindWindowEx($h, [IntPtr]::Zero, $one, [NullString]::Value); if ($n -ne [IntPtr]::Zero) { $h = $n } }; foreach ($m in 0x200, 0x201, 0x202) { $null = [V]::PostMessage($h, $m, [IntPtr][int]($m -eq 0x201), [IntPtr](60 * 65536 + 300)) } }
Until 'said shown'; $top = [V]::Top($app.Id)
Step '' 300
$null = [V]::SetWindowPos($top, [IntPtr]::Zero, -19000, 300, 1000, 640, 0x14); "resized to 1000x640:"; Step '' 700
Step 'scroll'; Step 'hide'; Step 'back'; Step 'into' 900
'Tab two times:'; 1..2 | % { Key 9; Start-Sleep -Milliseconds 300 }; Step 'tabbed' 900
'Escape:'; Key 27; Start-Sleep -Milliseconds 400; Step 'escaped' 300
'a click into the page:'; Press; Start-Sleep -Milliseconds 500; Step 'pressed'
Hold; $all = & $mine; "memory: app $([int]((Get-Process -Id $app.Id).PrivateMemorySize64 / 1MB)) MB, page $([int](($all | % { (Get-Process -Id $_.ProcessId).PrivateMemorySize64 } | Measure-Object -Sum).Sum / 1MB)) MB in $($all.Count) processes"
Step 'click'; Step 'gone' 1500; "left while the app goes on: $(Left)"
$null = New-Item -ItemType File "$out\again"; Until '(?s)STEP again.*said shown'; Hold; Step ''
if ($Kill) { $viewer = @(& $mine | ? { $_.Name -eq 'viewer.exe' }); Stop-Process -Id $app.Id -Force; Start-Sleep 3; "app killed: $(Left)" }
else { $null = New-Item -ItemType File "$out\end"; Start-Sleep 3; "app ended: $(Left)" }
Get-Content "$out\said.txt"
Judge $since
