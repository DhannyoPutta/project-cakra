# A hand for the real app on Windows. The app stands away from the screen and is reached only with
# messages to its own window and with UI Automation, which screen readers use. The mouse, the keyboard,
# the clipboard and the window of whoever works here are not touched.
#
#   . hand.ps1; show "C:\folder"; press 'Run 4 steps'; await 'All steps ran'; shot one; stop
#
# It needs the app as `app/test/pictured.dart` with the core beside it ($app), and a place for pictures ($out).
param([string]$app = "$env:LOCALAPPDATA\cakra-win\flutter-app\pictured\cakrawala-app.exe",
      [string]$out = "$env:LOCALAPPDATA\cakra-win\flutter-app\try")
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName System.Drawing
if (-not ('Hand' -as [type])) { Add-Type -ReferencedAssemblies System.Drawing @"
using System; using System.Text; using System.Drawing; using System.Runtime.InteropServices; using System.Threading;
public static class Hand {
  delegate bool P(IntPtr h, IntPtr l); public struct R { public int l, t, r, b; }
  [DllImport("user32.dll")] static extern bool EnumWindows(P p, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, P p, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder t, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder t, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int g, uint f);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] static extern uint MapVirtualKey(uint a, uint b);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern short VkKeyScan(char c);
  [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool on);
  [DllImport("user32.dll")] static extern bool SetKeyboardState(byte[] s);
  [DllImport("user32.dll")] static extern IntPtr SetFocus(IntPtr h);
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  public static IntPtr Top, View; static uint thread; static byte[] keys = new byte[256];
  static string Class(IntPtr h) { var t = new StringBuilder(99); GetClassName(h, t, 99); return t.ToString(); }
  public static string Title() { var t = new StringBuilder(300); GetWindowText(Top, t, 300); return t.ToString(); }
  public static bool Find(int pid) {
    Top = View = IntPtr.Zero;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && Class(h) == "CAKRAWALA" && IsWindowVisible(h)) Top = h; return true; }, IntPtr.Zero);
    if (Top == IntPtr.Zero) return false;
    EnumChildWindows(Top, (h, l) => { if (Class(h).StartsWith("FLUTTER")) View = h; return true; }, IntPtr.Zero);
    uint q; thread = GetWindowThreadProcessId(View, out q); return View != IntPtr.Zero;
  }
  // The keys that are held are shared only with the thread of the app, and only for a moment.
  static void With(Action what) { var me = GetCurrentThreadId(); AttachThreadInput(me, thread, true); try { what(); } finally { AttachThreadInput(me, thread, false); } }
  public static void Focus() { With(() => SetFocus(View)); Thread.Sleep(80); }
  static void Send(int vk, bool isUp) {
    uint scan = MapVirtualKey((uint)vk, 0); bool isFar = vk >= 0x21 && vk <= 0x2E; uint l = 1u | (scan << 16) | (isFar ? 1u << 24 : 0u); if (isUp) l |= 0xC0000000u;
    With(() => { keys[vk] = (byte)(isUp ? 0 : 0x80); if (vk == 0x10) keys[0xA0] = keys[vk]; if (vk == 0x11) keys[0xA2] = keys[vk]; SetKeyboardState(keys); PostMessage(View, isUp ? 0x101u : 0x100u, (IntPtr)vk, (IntPtr)unchecked((int)l)); Thread.Sleep(12); });
  }
  public static void Key(int vk, bool ctrl, bool shift) { if (ctrl) Send(0x11, false); if (shift) Send(0x10, false); Send(vk, false); Thread.Sleep(15); Send(vk, true); if (shift) Send(0x10, true); if (ctrl) Send(0x11, true); Thread.Sleep(25); }
  public static void Type(string text) { foreach (var c in text) { var k = VkKeyScan(c); if (k == -1 || (k >> 8) > 1) PostMessage(View, 0x102, (IntPtr)c, (IntPtr)1); else Key(k & 255, false, (k >> 8) == 1); Thread.Sleep(10); } }
  static IntPtr At(int x, int y) { return (IntPtr)((y << 16) | (x & 0xFFFF)); }
  public static void Move(int x, int y, bool isDown) { PostMessage(View, 0x200, (IntPtr)(isDown ? 1 : 0), At(x, y)); Thread.Sleep(12); }
  public static void Down(int x, int y) { PostMessage(View, 0x201, (IntPtr)1, At(x, y)); Thread.Sleep(30); }
  public static void Up(int x, int y) { PostMessage(View, 0x202, IntPtr.Zero, At(x, y)); Thread.Sleep(30); }
  public static void Size(int w, int h) { R r; GetWindowRect(Top, out r); SetWindowPos(Top, IntPtr.Zero, r.l, r.t, w, h, 0x14); }
  // As when the window comes to a screen with another scaling.
  public static void Scaled() { PostMessage(View, 0x2E2, IntPtr.Zero, IntPtr.Zero); Thread.Sleep(200); }
  public static void Close() { PostMessage(Top, 0x10, IntPtr.Zero, IntPtr.Zero); }
  public static int[] Place() { R r; GetWindowRect(View, out r); return new[] { r.l, r.t, r.r - r.l, r.b - r.t }; }
  // What the picture of the window has: how many colours, and a number that is another one for another picture.
  public static int Colours; public static long Seen;
  public static void Watch() {
    R r; GetWindowRect(Top, out r); using (var b = new Bitmap(r.r - r.l, r.b - r.t)) { using (var g = Graphics.FromImage(b)) { var dc = g.GetHdc(); PrintWindow(Top, dc, 2); g.ReleaseHdc(dc); }
      var set = new System.Collections.Generic.HashSet<int>(); long sum = 17; var all = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), System.Drawing.Imaging.ImageLockMode.ReadOnly, System.Drawing.Imaging.PixelFormat.Format32bppRgb);
      for (var y = 40; y < b.Height - 12; y += 2) for (var x = 12; x < b.Width - 12; x += 2) { var c = Marshal.ReadInt32(all.Scan0, y * all.Stride + 4 * x) & 0xFFFFFF; set.Add(c); sum = unchecked(sum * 31 + c); }
      b.UnlockBits(all); Colours = set.Count; Seen = sum; }
  }
  public static void Shot(string file) {
    R r; GetWindowRect(Top, out r); using (var b = new Bitmap(r.r - r.l, r.b - r.t)) { using (var g = Graphics.FromImage(b)) { var dc = g.GetHdc(); PrintWindow(Top, dc, 2); g.ReleaseHdc(dc); } b.Save(file); }
  }
}
"@ }
# What the app calls out by itself, such as a card that changed. Only from its own program.
if (-not ('Ears' -as [type])) { Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Threading;
public static class Ears {
  delegate void Heard(IntPtr hook, uint kind, IntPtr h, int of, int child, uint thread, uint time);
  [DllImport("user32.dll")] static extern IntPtr SetWinEventHook(uint a, uint b, IntPtr m, Heard f, uint pid, uint thread, uint flags);
  [DllImport("user32.dll")] static extern bool UnhookWinEvent(IntPtr h); [DllImport("user32.dll")] static extern int GetMessageW(out Msg m, IntPtr h, uint a, uint b); [DllImport("user32.dll")] static extern bool PostThreadMessageW(uint t, uint m, IntPtr w, IntPtr l); [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  [DllImport("oleacc.dll")] static extern int AccessibleObjectFromEvent(IntPtr h, int of, int child, [MarshalAs(UnmanagedType.IDispatch)] out object acc, out object c);
  struct Msg { public IntPtr h; public uint m; public IntPtr w, l; public uint t; public int x, y; }
  static readonly Dictionary<uint, string> kinds = new Dictionary<uint, string> { { 2, "alert" }, { 0x8005, "focus" }, { 0x800A, "state" }, { 0x800C, "name" }, { 0x800E, "value" }, { 0x8019, "live" } };
  static Heard keep; static uint own; public static List<string> All = new List<string>();
  static string NameOf(IntPtr h, int of, int child) { object a, c; try { if (AccessibleObjectFromEvent(h, of, child, out a, out c) != 0) return "?"; return (string)a.GetType().InvokeMember("accName", System.Reflection.BindingFlags.GetProperty, null, a, new object[] { c }) ?? ""; } catch (Exception) { return "?"; } }
  public static void Listen(int pid) {
    var ready = new ManualResetEvent(false);
    var t = new Thread(() => { own = GetCurrentThreadId(); keep = (k, kind, h, of, child, th, time) => { if (kinds.ContainsKey(kind)) lock (All) All.Add(kinds[kind] + " '" + NameOf(h, of, child).Replace("\n", "|") + "'"); };
      var hook = SetWinEventHook(1, 0x8030, IntPtr.Zero, keep, (uint)pid, 0, 0); ready.Set(); Msg m; while (GetMessageW(out m, IntPtr.Zero, 0, 0) > 0) { } UnhookWinEvent(hook); });
    t.IsBackground = true; t.SetApartmentState(ApartmentState.STA); t.Start(); ready.WaitOne();
  }
  public static string[] Take() { lock (All) { var now = All.ToArray(); All.Clear(); return now; } }
  public static void Over() { PostThreadMessageW(own, 0x12, IntPtr.Zero, IntPtr.Zero); }
}
"@ }
$null = New-Item -ItemType Directory -Force $out
# UI Automation as Narrator has it. The older one of .NET sees nothing inside a Flutter window.
if (-not ('Eyes' -as [type])) {
  Add-Type @"
using System; using System.Reflection; using System.Reflection.Emit; using System.Runtime.InteropServices;
public class Uia : ITypeLibImporterNotifySink {
  [DllImport("oleaut32.dll", CharSet = CharSet.Unicode, PreserveSig = false)] static extern void LoadTypeLibEx(string f, int k, [MarshalAs(UnmanagedType.Interface)] out object lib);
  public void ReportEvent(ImporterEventKind k, int c, string m) { }
  public Assembly ResolveRef(object lib) { return null; }
  public static void Make(string file) {
    object lib; LoadTypeLibEx("UIAutomationCore.dll", 2, out lib); Environment.CurrentDirectory = System.IO.Path.GetDirectoryName(file);
    new TypeLibConverter().ConvertTypeLibToAssembly(lib, System.IO.Path.GetFileName(file), TypeLibImporterFlags.None, new Uia(), null, null, "Automation", null).Save(System.IO.Path.GetFileName(file));
  }
}
"@
  $dll = "$out\Automation.dll"; if (-not (Test-Path $dll)) { [Uia]::Make($dll) }; Add-Type -Path $dll
  Add-Type -ReferencedAssemblies $dll @"
using System; using System.Collections.Generic; using Automation;
public class One { public string Kind, Name, Value = "", Said; public int X, Y; public bool IsFocused; public IUIAutomationElement It; }
public static class Eyes {
  static readonly IUIAutomation ui = (IUIAutomation)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("ff48dba4-60ef-4201-aa87-54103eef594e")));
  static IUIAutomationElement view;
  static readonly string[] kinds = "Button Calendar CheckBox ComboBox Edit Hyperlink Image ListItem List Menu MenuBar MenuItem ProgressBar RadioButton ScrollBar Slider Spinner StatusBar Tab TabItem Text ToolBar ToolTip Tree TreeItem Custom Group Thumb DataGrid DataItem Document SplitButton Window Pane Header HeaderItem Table TitleBar Separator".Split();
  public static void Look(IntPtr h) { view = ui.ElementFromHandle(h); }
  static string Line(string t) { return (t ?? "").Replace("\r", "").Replace("\n", "|"); }
  public static List<One> All() {
    var list = new List<One>(); var found = view.FindAll(TreeScope.TreeScope_Descendants, ui.CreateTrueCondition());
    for (var i = 0; i < found.Length; i++) try { list.Add(Read(found.GetElement(i))); } catch (Exception) { }
    return list;
  }
  static One Read(IUIAutomationElement it) {
    var r = it.CurrentBoundingRectangle; var k = it.CurrentControlType - 50000; var more = new List<string>();
    var one = new One { It = it, Kind = k >= 0 && k < kinds.Length ? kinds[k] : "" + k, Name = Line(it.CurrentName), X = (r.left + r.right) / 2, Y = (r.top + r.bottom) / 2, IsFocused = it.CurrentHasKeyboardFocus != 0 };
    var old = it.GetCurrentPattern(10018) as IUIAutomationLegacyIAccessiblePattern;
    if (old != null) {
      one.Value = Line(old.CurrentValue); var s = (long)old.CurrentState; var words = new[] { "off", "selected", "", "pressed", "ticked", "some", "", "", "", "open", "shut", "busy" };
      for (var b = 0; b < 12; b++) if ((s >> b & 1) != 0 && words[b] != "") more.Add(words[b]);
      if ((s >> 15 & 1) != 0) more.Add("hidden"); if (!string.IsNullOrEmpty(old.CurrentDescription)) more.Add("about='" + Line(old.CurrentDescription) + "'");
      if (!string.IsNullOrEmpty(old.CurrentDefaultAction)) more.Add("does=" + old.CurrentDefaultAction);
    }
    var t = it.GetCurrentPattern(10015) as IUIAutomationTogglePattern; if (t != null) more.Add(t.CurrentToggleState.ToString().Replace("ToggleState_", "toggle="));
    var g = it.GetCurrentPattern(10010) as IUIAutomationSelectionItemPattern; if (g != null) more.Add(g.CurrentIsSelected != 0 ? "is the selected one" : "can be selected");
    if (one.Value != "") more.Insert(0, "value='" + one.Value + "'"); if (one.IsFocused) more.Add("FOCUS");
    one.Said = (one.Kind + " '" + one.Name + "' " + string.Join(" ", more)).TrimEnd(); return one;
  }
  public static void Invoke(One one) {
    var p = one.It.GetCurrentPattern(10000) as IUIAutomationInvokePattern; if (p != null) p.Invoke(); else ((IUIAutomationLegacyIAccessiblePattern)one.It.GetCurrentPattern(10018)).DoDefaultAction();
  }
}
"@
}
# Set before anything starts, and for all that starts: a second app without it would stand on the screen and write into the owner's own folder.
$env:APP_AWAY = '1'; $env:CAKRAWALA_HOME = "$out\home"; $env:APP_PICTURES = $out
$script:run = $null; $script:before = [Hand]::GetForegroundWindow()
function show($folder, [switch]$terminal, $choice) {
  $env:APP_CHOICE = $choice
  $with = @(); if ($terminal) { $with += '--terminal' }; if ($folder) { $with += "`"$folder`"" }
  $script:run = if ($with) { Start-Process $app -ArgumentList $with -PassThru } else { Start-Process $app -PassThru }
  $end = (Get-Date).AddSeconds(20); while (-not [Hand]::Find($run.Id)) { if ((Get-Date) -gt $end -or $run.HasExited) { "NO WINDOW, ended: $($run.HasExited)"; return }; Start-Sleep -Milliseconds 100 }
  [Eyes]::Look([Hand]::View); [Hand]::Focus()
}
# The one that is still open from the script before.
function join { $script:run = Get-Process | Where-Object { $_.Path -eq $app } | Select-Object -First 1; if (-not $run -or -not [Hand]::Find($run.Id)) { 'NOT OPEN'; return }; [Eyes]::Look([Hand]::View) }
# One more, while the first is open. It gives its number.
function second($folder) { $env:APP_PICTURES = $null; $p = Start-Process $app -ArgumentList "`"$folder`"" -PassThru; $env:APP_PICTURES = $out; $p }
# Everything that a screen reader can come to: kind, name, value, state.
function read { foreach ($one in [Eyes]::All()) { $one.Said } }
# One by its name: exact, or `*` for the rest.
function find($name, $kind, $s = 10) {
  $end = (Get-Date).AddSeconds($s)
  do { foreach ($one in [Eyes]::All()) { if ($one.Name -like $name -and (-not $kind -or $one.Kind -eq $kind)) { return $one } }; Start-Sleep -Milliseconds 150 } while ((Get-Date) -lt $end)
}
function await($name, $s = 60) { $t = [Diagnostics.Stopwatch]::StartNew(); if (find $name $null $s) { "  there after $($t.ElapsedMilliseconds) ms: $name" } else { "  NEVER: $name" } }
# With the pointer, where the tree says that it is.
function press($name, $kind) { $one = find $name $kind; if (-not $one) { "  NOTHING CALLED: $name"; return }; $p = [Hand]::Place(); click ($one.X - $p[0]) ($one.Y - $p[1]) }
function click($x, $y) { [Hand]::Move($x, $y, $false); [Hand]::Down($x, $y); [Hand]::Up($x, $y); Start-Sleep -Milliseconds 350 }
function drag($x, $y, $to, $down) { [Hand]::Move($x, $y, $false); [Hand]::Down($x, $y); foreach ($i in 1..12) { [Hand]::Move([int]($x + ($to - $x) * $i / 12), [int]($y + ($down - $y) * $i / 12), $true) }; [Hand]::Up($to, $down); Start-Sleep -Milliseconds 350 }
# With the way that a screen reader has.
function invoke($name) { $one = find $name; if (-not $one) { "  NOTHING CALLED: $name"; return }; [Eyes]::Invoke($one); Start-Sleep -Milliseconds 350 }
$keys = @{ Enter = 13; Tab = 9; Escape = 27; Space = 32; Left = 37; Up = 38; Right = 39; Down = 40; Home = 36; End = 35; Delete = 46; Back = 8; F6 = 117; PageDown = 34; Menu = 93 }
function key($what, $times = 1) { $parts = $what -split '\+'; $last = $parts[-1]; $vk = if ($keys[$last]) { $keys[$last] } else { [int][char]$last.ToUpper() }; foreach ($i in 1..$times) { [Hand]::Key($vk, ($parts -contains 'ctrl'), ($parts -contains 'shift')) }; Start-Sleep -Milliseconds 120 }
function words($text) { [Hand]::Type($text); Start-Sleep -Milliseconds 200 }
# What has the keyboard, as a screen reader would say it.
function focused { foreach ($one in [Eyes]::All()) { if ($one.IsFocused) { $one.Said } } }
# The app takes the picture itself (`app/test/pictured.dart`), without the frame of its window. Windows does not always hand it out.
function shot($name) { $null = New-Item -ItemType File -Force "$out\$name.now"; foreach ($i in 1..100) { if (-not (Test-Path "$out\$name.now")) { return }; Start-Sleep -Milliseconds 50 }; "  NO PICTURE: $name" }
# Only what this app started: the core, its steps and its shell. Windows gives numbers again, so what is older than its parent is somebody else's.
function mine { $here = Split-Path $app; $list = @(Get-CimInstance Win32_Process); $ids = @(($list | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($here) }).ProcessId) + $script:known
  do { $n = $ids.Count; $ids += @($list | Where-Object { $one = $_; $ids -contains $one.ParentProcessId -and $ids -notcontains $one.ProcessId -and ($list | Where-Object { $_.ProcessId -eq $one.ParentProcessId -and $_.CreationDate -le $one.CreationDate }) } | ForEach-Object ProcessId) } while ($ids.Count -gt $n)
  $script:known = @($ids | Where-Object { $_ } | Select-Object -Unique); $list | Where-Object { $known -contains $_.ProcessId } }
$script:known = @()
# From the start of the program: when its window shows, when something is drawn in it, and when the board can be read.
function first($folder, $name, $app = $script:app) {
  $t = [Diagnostics.Stopwatch]::StartNew(); $script:run = Start-Process $app -ArgumentList "`"$folder`"" -PassThru
  while (-not [Hand]::Find($run.Id)) { if ($t.ElapsedMilliseconds -gt 30000) { 'NO WINDOW'; return }; Start-Sleep -Milliseconds 5 }; $window = $t.ElapsedMilliseconds
  $said = @("window $window"); $old = $null; $rows = $null; [Eyes]::Look([Hand]::View)
  while ($t.ElapsedMilliseconds -lt 12000) {
    [Hand]::Watch(); if ([Hand]::Seen -ne $old) { $old = [Hand]::Seen; $said += "$([Hand]::Colours) colours $($t.ElapsedMilliseconds)" }
    if (-not $rows -and ($n = [Eyes]::All().Count) -gt 40) { $rows = 1; $said += "readable $($t.ElapsedMilliseconds)" }
    Start-Sleep -Milliseconds 20
  }
  "  ${name}: $($said -join ', ')"
}
function stop([switch]$kill) {
  $all = @(mine); $running = $all.Count; $names = $all.Name -join ', '; $t = [Diagnostics.Stopwatch]::StartNew(); if ($kill) { Stop-Process -Id $run.Id -Force } else { [Hand]::Close() }
  $null = $run.WaitForExit(12000); $gone = $t.ElapsedMilliseconds; while ($t.ElapsedMilliseconds -lt 15000 -and (mine)) { Start-Sleep -Milliseconds 100 }
  "  $running programs ($names), the app gone after $gone ms, all gone after $($t.ElapsedMilliseconds) ms, left: $(@(mine | ForEach-Object Name) -join ', ')"
  $now = [Hand]::GetForegroundWindow(); $its = (Get-Process | Where-Object { $_.MainWindowHandle -eq $now } | Select-Object -First 1).Name
  "  the window in front is as before: $($now -eq $before) $(if ($now -ne $before) { $its })"
}
