using System;
using System.Runtime.InteropServices;

namespace Starzline.UI
{
    static class Native
    {
        [DllImport("user32.dll")] static extern short GetKeyState(int k);
        [DllImport("user32.dll")] static extern short GetAsyncKeyState(int k);
        public static bool Down(int vk) => (GetKeyState(vk) & 0x8000) != 0;
        /// <summary>Ctrl+click and middle-click open links without switching to them, like other browsers.</summary>
        public static bool OpenInBackground() => ((GetAsyncKeyState(0x11) & 0x8000) != 0 && (GetAsyncKeyState(0x10) & 0x8000) == 0) || (GetAsyncKeyState(0x04) & 0x8001) != 0;

        [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
        [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
        [StructLayout(LayoutKind.Sequential)] public struct MONITORINFO { public int size; public RECT monitor, work; public int flags; }
        [DllImport("user32.dll")] public static extern IntPtr MonitorFromWindow(IntPtr h, int flags);
        [DllImport("user32.dll")] public static extern bool GetMonitorInfo(IntPtr m, ref MONITORINFO i);
        [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int t, int flags);
        [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
        [DllImport("user32.dll")] public static extern int SetWindowLong(IntPtr h, int i, int v);
        [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
        [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
        [DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr h, int attr, ref int v, int size);
        public static void DarkFrame(IntPtr h, bool dark) { var v = dark ? 1 : 0; DwmSetWindowAttribute(h, 20, ref v, 4); }
        public static void BorderColor(IntPtr h, System.Windows.Media.Color c) { var v = c.R | c.G << 8 | c.B << 16; DwmSetWindowAttribute(h, 34, ref v, 4); }
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] public static extern int RegisterApplicationRestart(string args, int flags);
        [DllImport("shell32.dll", CharSet = CharSet.Unicode)] public static extern int SetCurrentProcessExplicitAppUserModelID(string id);
    }
}
