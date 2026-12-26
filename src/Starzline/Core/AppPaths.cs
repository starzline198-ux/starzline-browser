using System;
using System.IO;
using System.Text;

namespace Starzline.Core
{
    /// <summary>Every file Starzline writes lives under one folder, so uninstalling or moving a profile is simple.</summary>
    static class AppPaths
    {
        public static string Data { get; private set; }
        public static string Engine => Path.Combine(Data, "Engine");
        public static string Favicons => Path.Combine(Data, "Favicons");
        public static string File(string name) => Path.Combine(Data, name);

        public static void Init(string overrideDir)
        {
            Data = string.IsNullOrWhiteSpace(overrideDir)
                ? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Starzline")
                : Path.GetFullPath(overrideDir);
            Directory.CreateDirectory(Data);
            Directory.CreateDirectory(Favicons);
        }
    }

    static class Log
    {
        static readonly object Gate = new object();
        public static void Error(string where, Exception ex) => Write(where + ": " + ex);
        public static void Write(string line)
        {
            try
            {
                lock (Gate)
                {
                    var f = AppPaths.File("starzline.log");
                    if (File.Exists(f) && new FileInfo(f).Length > 512 * 1024) File.Delete(f);
                    File.AppendAllText(f, DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss ") + line + Environment.NewLine, Encoding.UTF8);
                }
            }
            catch { /* logging must never take the browser down */ }
        }
    }
}
