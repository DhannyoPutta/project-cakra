# tokens.ps1 PID : what Windows says about each program below this one: in a box or not, how trusted, which rights.
param($Root)
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Security.Principal;
public static class T {
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint a, bool i, int p); [DllImport("advapi32.dll")] static extern bool OpenProcessToken(IntPtr p, uint a, out IntPtr t);
  [DllImport("advapi32.dll")] static extern bool GetTokenInformation(IntPtr t, int c, IntPtr b, int n, out int r); [DllImport("advapi32.dll")] static extern IntPtr GetSidSubAuthority(IntPtr s, int n);
  static IntPtr Get(IntPtr t, int c) { int n; GetTokenInformation(t, c, IntPtr.Zero, 0, out n); if (n < 8) n = 8; IntPtr b = Marshal.AllocHGlobal(n); return GetTokenInformation(t, c, b, n, out n) ? b : IntPtr.Zero; }
  public static string Say(int pid) { IntPtr t; if (!OpenProcessToken(OpenProcess(0x1000, false, pid), 8, out t)) return "token closed to us";
    IntPtr box = Get(t, 29), caps = Get(t, 30), sid = Get(t, 31), level = Get(t, 25);
    string s = "box " + (box != IntPtr.Zero && Marshal.ReadInt32(box) != 0) + ", rights " + (caps == IntPtr.Zero ? -1 : Marshal.ReadInt32(caps)) + ", level 0x" + (level == IntPtr.Zero ? "?" : Marshal.ReadInt32(GetSidSubAuthority(Marshal.ReadIntPtr(level), 0)).ToString("x"));
    if (sid != IntPtr.Zero && Marshal.ReadIntPtr(sid) != IntPtr.Zero) s += ", " + new SecurityIdentifier(Marshal.ReadIntPtr(sid)).Value.Substring(0, 28) + "..."; return s; }
}
"@
$all = Get-CimInstance Win32_Process
function Below($id, $deep) { foreach ($one in $all | ? { $_.ParentProcessId -eq $id }) {
  $kind = if ($one.CommandLine -match '--type=(\S+)') { $matches[1] } else { '' }; if ($one.CommandLine -match '--utility-sub-type=(\S+)') { $kind += ' ' + $matches[1] }
  "$('  ' * $deep)$($one.Name) $kind : $([T]::Say($one.ProcessId)), $([int]((Get-Process -Id $one.ProcessId).PrivateMemorySize64 / 1MB)) MB"; Below $one.ProcessId ($deep + 1) } }
Below $Root 0
