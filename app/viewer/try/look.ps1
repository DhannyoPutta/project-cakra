# Asks Windows where the page is in the window of the app and who has the keyboard. The other scripts read it in.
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
$mine = { @(Get-CimInstance Win32_Process | ? { ($_.Name -eq 'viewer.exe') -or ($_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine -match 'cakrawala\.page') }) }
function Left { "$(@(& $mine).Count) processes, $(@(Get-ChildItem "$env:LOCALAPPDATA\Packages" -Filter 'cakrawala.page.*').Count) boxes" }
