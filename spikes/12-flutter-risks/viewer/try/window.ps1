# The viewer without a test inside: follows the window, what is on top, and what stays after it is killed.
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class V {
  public struct R { public int L, T, Rr, B; } public delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(P p, IntPtr l); [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr w, P p, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p); [DllImport("user32.dll")] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r); [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f); [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static string Name(IntPtr h) { var s = new StringBuilder(99); GetClassName(h, s, 99); return s.ToString(); }
  public static IntPtr Top(uint pid) { IntPtr f = IntPtr.Zero; EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && Name(h) == "FLUTTER_RUNNER_WIN32_WINDOW") f = h; return true; }, IntPtr.Zero); return f; }
  public static string Kids(IntPtr top) { R t; GetWindowRect(top, out t); var o = new List<string>(); EnumChildWindows(top, (h, l) => { R r; GetWindowRect(h, out r); o.Add(Name(h) + " at " + (r.L - t.L) + "," + (r.T - t.T) + " size " + (r.Rr - r.L) + "x" + (r.B - r.T)); return true; }, IntPtr.Zero); return string.Join("; ", o.GetRange(0, Math.Min(3, o.Count))); }
}
"@
$here = "$env:LOCALAPPDATA\cakra-win\flutter-viewer"; $env:APP_AWAY = '1'
$app = Start-Process "$here\app\build\windows\x64\runner\Release\closed_viewer.exe" -ArgumentList "`"$here\pages\plot.html`"" -PassThru; Start-Sleep 5
$top = [V]::Top($app.Id); "start:   $([V]::Kids($top))"
$null = [V]::SetWindowPos($top, [IntPtr]::Zero, -19000, 300, 0, 0, 0x15); Start-Sleep -Milliseconds 300; "moved:   $([V]::Kids($top))"
$null = [V]::SetWindowPos($top, [IntPtr]::Zero, 0, 0, 900, 600, 0x16); Start-Sleep -Milliseconds 700; "smaller: $([V]::Kids($top))"
& "$here\capture\Release\capture.exe" "$($top.ToInt64())" "$here\out\window.bmp"
$mine = { Get-CimInstance Win32_Process -Filter "name = 'msedgewebview2.exe'" | ? { $_.CommandLine -match 'closed-viewer-' } }
"memory: app $([int]((Get-Process -Id $app.Id).PrivateMemorySize64 / 1MB)) MB, viewer $([int]((& $mine | % { (Get-Process -Id $_.ProcessId).PrivateMemorySize64 } | Measure-Object -Sum).Sum / 1MB)) MB in $((& $mine).Count) processes"
$app.Kill(); Start-Sleep 5; "killed: processes $(@(& $mine).Count), folders $((Get-ChildItem $env:TEMP -Filter 'closed-viewer-*').Count)"
Remove-Item -Recurse -Force "$env:TEMP\closed-viewer-*"
