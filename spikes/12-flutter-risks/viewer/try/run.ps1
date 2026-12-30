# run.ps1 NAME WALLS "PAGES" : one start of the viewer off screen, next to a server that hears everything.
# WALLS is "none", "all", or some of "rules requests switches script private".
param($Name, $Walls, $Pages, $More = "")
$here = "$env:LOCALAPPDATA\cakra-win\flutter-viewer"; $out = "$here\out\$Name"
Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue; $null = New-Item -ItemType Directory $out
if (Get-Process closed_viewer -ErrorAction SilentlyContinue) { "another run goes on"; exit }
$ears = Start-Process node -ArgumentList "`"$here\app\try\ears.mjs`"", "`"$out\heard.txt`"" -PassThru -WindowStyle Hidden
Start-Sleep -Milliseconds 700
$env:VIEWER_TEST = $out; $env:APP_AWAY = '1'; if ($Walls -ne 'all') { $env:VIEWER_WALLS = $Walls }
$env:VIEWER_MORE = "--disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --log-net-log=`"$out\net.json`" $More"
$app = Start-Process "$here\app\build\windows\x64\runner\Release\closed_viewer.exe" -ArgumentList ($Pages.Split(' ') | % { "`"$here\pages\$_.html`"" }) -PassThru
if (-not $app.WaitForExit(45000)) { "did not end"; $app.Kill() }
Start-Sleep 1; Stop-Process $ears
"== $Name ($Walls) heard:"; Get-Content "$out\heard.txt" | ? { $_ -notmatch 'listens' } | Group-Object | % { "  $($_.Count) x $($_.Name)" }
"left: folders $((Get-ChildItem $env:TEMP -Filter 'closed-viewer-*').Count), processes $((Get-CimInstance Win32_Process -Filter "name = 'msedgewebview2.exe'" | ? { $_.CommandLine -match 'closed-viewer-' }).Count)"
