# Asks Windows where the page is in the window of the app and who has the keyboard. The other scripts read it in.
[Diagnostics.Process]::GetCurrentProcess().PriorityClass = 'BelowNormal'  # What it starts gets the same.
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class V {
  public struct R { public int L, T, Rr, B; } public delegate bool P(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct G { public int Size, Flags; public IntPtr Active, Focus, Capture, Menu, Move, Caret; public R At; }
  [DllImport("user32.dll")] public static extern bool EnumWindows(P p, IntPtr l); [DllImport("user32.dll")] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p); [DllImport("user32.dll")] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r); [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h); [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint c);
  [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint t, ref G g); [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
  public static string Name(IntPtr h) { var s = new StringBuilder(99); GetClassName(h, s, 99); return s.ToString(); }
  public static IntPtr Top(uint pid) { IntPtr f = IntPtr.Zero; EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && Name(h) == "CAKRAWALA") f = h; return true; }, IntPtr.Zero); return f; }
  static string At(IntPtr h, R t) { R r; GetWindowRect(h, out r); return (IsWindowVisible(h) ? "" : "(hidden) ") + (r.L - t.L) + "," + (r.T - t.T) + " " + (r.Rr - r.L) + "x" + (r.B - r.T); }
  public static IntPtr Focus(IntPtr top) { uint p; var g = new G(); g.Size = Marshal.SizeOf(g); GetGUIThreadInfo(GetWindowThreadProcessId(top, out p), ref g); return g.Focus; }
  public static string Say(IntPtr top) { R t; GetWindowRect(top, out t); IntPtr f = FindWindowEx(top, IntPtr.Zero, "CakrawalaPageFrame", null), v = FindWindowEx(top, IntPtr.Zero, "FLUTTERVIEW", null); IntPtr p = FindWindowEx(f, IntPtr.Zero, "CakrawalaPage", null), k = FindWindowEx(p, IntPtr.Zero, null, null);
    bool above = false; for (IntPtr h = v; h != IntPtr.Zero; h = GetWindow(h, 3)) if (h == f) above = true;
    return f == IntPtr.Zero ? "no page; keyboard " + Name(Focus(top)) : "frame " + At(f, t) + (above ? ", above Flutter" : ", BELOW Flutter") + "; page " + At(p, t) + "; browser " + At(k, t) + "; keyboard " + Name(Focus(top)) + (GetForegroundWindow() == top ? "; IN FRONT" : ""); }
}
"@
# Only what these tests started: by the folder of the program, and for the browser by the box that it keeps its files in.
# WhatsApp, Windows Search and others have programs with the same name.
$mine = { @(Get-CimInstance Win32_Process | ? { ($_.Name -in 'viewer.exe', 'viewer_try.exe' -and $_.ExecutablePath -like "$env:LOCALAPPDATA\cakra-win\flutter-viewer\*") -or
  ($_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine -match '--user-data-dir="?[^"]*\\Packages\\cakrawala\.page\.[0-9a-f]{32}\\') }) }
function Left { "$(@(& $mine).Count) processes, $(@(Get-ChildItem "$env:LOCALAPPDATA\Packages" -Filter 'cakrawala.page.*').Count) boxes" }
# What Windows wrote down about crashes since then: event 1000, and each error window that the user saw. Windows needs
# some seconds for the first. A log that cannot be read is an error and not a zero.
function Crashes($since) {
  Start-Sleep -Seconds 8
  foreach ($log in 'Application', 'System') { $null = Get-WinEvent -LogName $log -MaxEvents 1 -ErrorAction Stop }
  $all = @(Get-WinEvent -FilterHashtable @{ LogName = 'Application'; Id = 1000; StartTime = $since } -ErrorAction SilentlyContinue) + @(Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Application Popup'; StartTime = $since } -ErrorAction SilentlyContinue)
  @($all | ? { "$(($_.Properties | % Value) -join ' ')" -match 'msedgewebview2|viewer|cakrawala|probe' } | Sort-Object TimeCreated | % { "$($_.TimeCreated.ToString('HH:mm:ss')) event $($_.Id) $((($_.Properties | Select-Object -First 7 | % Value) -join ' ') -replace '\s+', ' ')" })
}
# In the real app nobody counts in the box, and Windows says nothing about a crash there. So this holds on to the programs of
# the page and reads later how they ended. The crash reporter is gone before that, and is not seen here.
$held = @{}
function Hold { foreach ($one in & $mine) { $key = "$($one.ProcessId) $($one.CreationDate.Ticks)"; if ($held[$key]) { continue }
  $type = if ($one.CommandLine -match '--type=([\w-]+)') { $matches[1] } else { $one.Name }
  try { $process = [Diagnostics.Process]::GetProcessById($one.ProcessId); $null = $process.Handle; $held[$key] = @{ Type = $type; Process = $process } } catch { $held[$key] = @{ Type = $type } } } }
# All codes of a crash begin with 8 or C. One that somebody ended has a small number or FFFFFFFF.
function Ended { foreach ($one in $held.Values) { if (-not $one.Process) { "$($one.Type), which nobody watched"; continue }
  if ($one.Process.HasExited) { $code = '{0:x8}' -f $one.Process.ExitCode; if ($code -match '^[89a-e]') { "$($one.Type) $code" } } } }
# The last line of each test. No event is no proof that nothing crashed: the viewer keeps Windows quiet about what is in the box.
function Judge($since, $bad = 0) {
  $all = @(Crashes $since); $all; $ended = @(Ended); $ended | % { "FAILED: crashed in the box: $_" }
  if ($held.Count) { "watched from outside: $($held.Count) programs, $($ended.Count) crashed (the crash reporter is not among them)" }
  if ($all.Count) { "FAILED: $($all.Count) crashes in the event log, so the user saw them" } else { 'crashes in the event log: 0' }
  if ($all.Count -or $ended.Count -or $bad) { exit 1 } }
