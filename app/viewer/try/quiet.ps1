# quiet.ps1 [-Until FILE] [-Beside NAME] : says whether the computer is free for tests: `quiet`, or who is in the way. With
# -Until it waits, says something only when somebody gets in the way or Windows shows an error window, and ends when the
# file is gone. -Beside is a program that may stay, also over the whole screen, because its owner said so.
param($Until, $Beside)
[Diagnostics.Process]::GetCurrentProcess().PriorityClass = 'BelowNormal'
Add-Type @"
using System; using System.Collections.Generic; using System.Text; using System.Runtime.InteropServices;
public static class Q {
  public struct R { public int L, T, Rr, B; } [StructLayout(LayoutKind.Sequential)] public struct M { public int Size; public R All, Work; public int Flags; } delegate bool P(IntPtr h, IntPtr l);
  [DllImport("shell32.dll")] public static extern int SHQueryUserNotificationState(out int state);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r); [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr h, uint f); [DllImport("user32.dll")] static extern bool GetMonitorInfo(IntPtr m, ref M i);
  [DllImport("user32.dll")] static extern bool EnumWindows(P p, IntPtr l); [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h); [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  // The program in front, and whether it fills its screen.
  public static uint Front(out bool fills) { IntPtr h = GetForegroundWindow(); uint p; GetWindowThreadProcessId(h, out p); R r; GetWindowRect(h, out r); M m = new M(); m.Size = Marshal.SizeOf(m); GetMonitorInfo(MonitorFromWindow(h, 2), ref m);
    fills = r.L <= m.All.L && r.T <= m.All.T && r.Rr >= m.All.Rr && r.B >= m.All.B; return p; }
  public static List<string> Seen() { var all = new List<string>(); EnumWindows((h, l) => { if (!IsWindowVisible(h)) return true; uint p; GetWindowThreadProcessId(h, out p); var s = new StringBuilder(300); GetWindowText(h, s, 300); all.Add(h + "|" + p + "|" + s); return true; }, IntPtr.Zero); return all; }
}
"@
function May($name) { $Beside -and $name -like "$Beside*" }
function Who {
  $state = 0; $fills = $false; $null = [Q]::SHQueryUserNotificationState([ref] $state)
  if ($state -in 2, 3, 4) {
    $front = (Get-Process -Id ([Q]::Front([ref] $fills)) -ErrorAction SilentlyContinue).Name
    # If the one in front does not fill the screen, it is the one that may.
    if (-not (May $front) -and ($fills -or -not (Get-Process "$Beside*" -ErrorAction SilentlyContinue) -or -not $Beside)) { return "$front fills the screen (state $state)" }
  }
  $game = Get-Process | ? { -not (May $_.Name) -and ($_.Path -match '\\(steamapps\\common|Epic Games|GOG Galaxy\\Games|GOG Games|XboxGames|EA Games|Riot Games|Ubisoft Game Launcher\\games)\\' -and $_.Path -notmatch '\\Epic Games\\(Launcher|Epic Online Services)\\|wallpaper_engine|SteamVR' -or $_.Name -match '^(Astro|NeedForSpeed)') } | Select-Object -First 1
  if ($game) { return "$($game.Name) runs" }
}
# Error windows: of WerFault, of the browser in the box, or the old kind of Windows, which belongs to none of them.
function Errors { foreach ($one in [Q]::Seen()) { $handle, $id, $title = $one -split '\|', 3; $name = (Get-Process -Id $id -ErrorAction SilentlyContinue).Name
  if ($name -in 'WerFault', 'msedgewebview2' -or $title -match 'Application Error|has stopped working') { "$handle $name '$title'" } } }
if (-not $Until) { $who = Who; if ($who) { $who } else { 'quiet' }; exit }
$before = @(Errors)
while (Test-Path $Until) {
  $who = Who; if ($who) { $who; exit }
  $new = @(Errors | ? { $before -notcontains $_ }); if ($new.Count) { "AN ERROR WINDOW IS ON THE SCREEN: $($new -join ', ')"; exit }
  Start-Sleep -Milliseconds 700
}
