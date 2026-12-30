# quiet.ps1 [-Until FILE] : says whether the computer is free for tests: `quiet`, or who is in the way. With -Until it
# waits, says something only when somebody gets in the way, and ends when the file is gone.
param($Until)
Add-Type -Namespace Q -Name Shell -MemberDefinition '[DllImport("shell32.dll")] public static extern int SHQueryUserNotificationState(out int state);'
function Who {
  $state = 0; $null = [Q.Shell]::SHQueryUserNotificationState([ref] $state)
  if ($state -in 2, 3, 4) { return "a program fills the screen (state $state)" }
  $game = Get-Process | ? { $_.Path -match '\\(steamapps\\common|Epic Games|GOG Galaxy\\Games|GOG Games|XboxGames|EA Games|Ubisoft Game Launcher\\games)\\' -and $_.Path -notmatch '\\Epic Games\\(Launcher|Epic Online Services)\\|wallpaper_engine|SteamVR' -or $_.Name -match '^(Astro|NeedForSpeed)' } | Select-Object -First 1
  if ($game) { return "$($game.Name) runs" }
}
if (-not $Until) { $who = Who; if ($who) { $who } else { 'quiet' }; exit }
while (Test-Path $Until) { $who = Who; if ($who) { $who; exit }; Start-Sleep -Seconds 2 }
