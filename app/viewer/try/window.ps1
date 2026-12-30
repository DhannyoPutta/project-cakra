# window.ps1 : starts the app of `app.dart` off screen and asks Windows after each step where the page is and who has the keyboard.
param([switch] $Kill)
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
$here = "$env:LOCALAPPDATA\cakra-win\flutter-viewer"; $out = "$here\out\window"; Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue; $null = New-Item -ItemType Directory $out
node -e "import('file:///' + process.argv[1].replaceAll('\\','/')).then((m) => require('fs').writeFileSync(process.argv[2], m.plain))" "$here\viewer\try\pages.mjs" "$out\page.html"
$env:APP_AWAY = '1'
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
$mine = { @(Get-CimInstance Win32_Process | ? { ($_.Name -eq 'viewer.exe') -or ($_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine -match 'cakrawala\.page') }) }
$all = & $mine; "memory: app $([int]((Get-Process -Id $app.Id).PrivateMemorySize64 / 1MB)) MB, page $([int](($all | % { (Get-Process -Id $_.ProcessId).PrivateMemorySize64 } | Measure-Object -Sum).Sum / 1MB)) MB in $($all.Count) processes"
Step 'click'; Step 'gone' 1500; "left while the app goes on: $(@(& $mine).Count) processes, $(@(Get-ChildItem "$env:LOCALAPPDATA\Packages" -Filter 'cakrawala.page.*').Count) boxes"
$null = New-Item -ItemType File "$out\again"; Until '(?s)STEP again.*said shown'; Step ''
if ($Kill) { $viewer = @(& $mine | ? { $_.Name -eq 'viewer.exe' }); Stop-Process -Id $app.Id -Force; Start-Sleep 3; "app killed: $(@(& $mine).Count) processes, $(@(Get-ChildItem "$env:LOCALAPPDATA\Packages" -Filter 'cakrawala.page.*').Count) boxes" }
else { $null = New-Item -ItemType File "$out\end"; Start-Sleep 3; "app ended: $(@(& $mine).Count) processes, $(@(Get-ChildItem "$env:LOCALAPPDATA\Packages" -Filter 'cakrawala.page.*').Count) boxes" }
Get-Content "$out\said.txt"
