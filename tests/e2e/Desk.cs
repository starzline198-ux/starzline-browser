// Starts a program on a separate, invisible Windows desktop, so tests never take the keyboard or cover the screen.
// usage: desk.exe <desktop name> <pid file> <command line…>   Input and output are passed straight through.
using System; using System.IO; using System.Runtime.InteropServices; using System.Text;
static class Desk {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct SI { public int cb; public string r1, desktop, title; public int x, y, xs, ys, xc, yc, fill, flags; public short show, r2; public IntPtr r3, i, o, e; }
  [StructLayout(LayoutKind.Sequential)] struct PI { public IntPtr p, t; public int pid, tid; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr CreateDesktopW(string n, IntPtr a, IntPtr b, int f, uint access, IntPtr sa);
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CreateProcessW(string app, StringBuilder cmd, IntPtr a, IntPtr b, bool inherit, int flags, IntPtr env, string dir, ref SI si, out PI pi);
  [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n); [DllImport("kernel32.dll")] static extern bool SetHandleInformation(IntPtr h, int m, int f); [DllImport("kernel32.dll")] static extern int WaitForSingleObject(IntPtr h, int ms); [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr h, out int c);
  static int Main(string[] a) {
    if (CreateDesktopW(a[0], IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero) == IntPtr.Zero) { Console.Error.WriteLine("no desktop " + Marshal.GetLastWin32Error()); return 90; }
    var cmd = new StringBuilder(); for (int n = 2; n < a.Length; n++) { if (n > 2) cmd.Append(' '); cmd.Append(a[n].IndexOf(' ') >= 0 ? "\"" + a[n] + "\"" : a[n]); }
    var si = new SI(); si.cb = Marshal.SizeOf(si); si.desktop = a[0]; si.flags = 0x100; si.i = GetStdHandle(-10); si.o = GetStdHandle(-11); si.e = GetStdHandle(-12); foreach (var h in new[] { si.i, si.o, si.e }) SetHandleInformation(h, 1, 1);
    PI pi; if (!CreateProcessW(null, cmd, IntPtr.Zero, IntPtr.Zero, true, 0, IntPtr.Zero, null, ref si, out pi)) { Console.Error.WriteLine("no process " + Marshal.GetLastWin32Error()); return 91; }
    File.WriteAllText(a[1], pi.pid.ToString()); WaitForSingleObject(pi.p, -1); int c; GetExitCodeProcess(pi.p, out c); return c; } }
