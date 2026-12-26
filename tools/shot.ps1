# Saves a picture of one window with its menus and panels, even when it's behind others. usage: shot.ps1 <pid> <out.png> [title contains]
param([int]$ProcessId, [string]$Out, [string]$Title = '')
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Text; using System.Drawing; using System.Runtime.InteropServices;
public static class Shot {
  [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr v);
  delegate bool CB(IntPtr h, IntPtr l); [DllImport("user32.dll")] static extern bool EnumWindows(CB f, IntPtr l); [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr h, out int p); [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h); [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r); [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr dc, int f); [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, int w);
  struct R { public int L,T,Rt,B; }
  public static string Go(int pid, string file, string title) { SetProcessDpiAwarenessContext(new IntPtr(-4)); IntPtr best = IntPtr.Zero; int area = 0; var all = new System.Collections.Generic.List<IntPtr>(); EnumWindows((h,l)=>{ int p; GetWindowThreadProcessId(h, out p); if (p != pid || !IsWindowVisible(h)) return true; all.Insert(0, h); R r; GetWindowRect(h, out r); var s = new StringBuilder(300); GetWindowText(h, s, 300); int a = (r.Rt-r.L)*(r.B-r.T); if (a > area && (title == "" || s.ToString().Contains(title))) { area = a; best = h; } return true; }, IntPtr.Zero);
    if (best == IntPtr.Zero) return "no window"; R q; GetWindowRect(best, out q); using (var b = new Bitmap(q.Rt-q.L, q.B-q.T)) { using (var g = Graphics.FromImage(b)) { var dc = g.GetHdc(); PrintWindow(best, dc, 2); g.ReleaseHdc(dc); foreach (var h in all) { R r; GetWindowRect(h, out r); if (h == best || r.Rt <= r.L || r.B <= r.T || GetWindow(h, 4) != best && GetWindow(GetWindow(h, 4), 4) != best) continue; using (var m = new Bitmap(r.Rt-r.L, r.B-r.T)) { using (var mg = Graphics.FromImage(m)) { var mdc = mg.GetHdc(); PrintWindow(h, mdc, 2); mg.ReleaseHdc(mdc); } g.DrawImage(m, r.L-q.L, r.T-q.T); } } } b.Save(file); return b.Width + "x" + b.Height; } }
}
'@
[Shot]::Go($ProcessId, $Out, $Title)
