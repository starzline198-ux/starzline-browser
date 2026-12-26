using System;
using System.Collections.Generic;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using System.Windows.Media.Imaging;

namespace Starzline.Core
{
    /// <summary>Site icons: one small PNG per site on disk, and a short list of decoded ones in memory.</summary>
    static class Favicons
    {
        static readonly Dictionary<string, BitmapSource> cache = new Dictionary<string, BitmapSource>();
        static readonly Queue<string> order = new Queue<string>();

        static string PathFor(string host)
        {
            using (var sha = SHA1.Create())
                return Path.Combine(AppPaths.Favicons, BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(host))).Replace("-", "") + ".png");
        }

        public static byte[] Bytes(string url)
        {
            var h = Omnibox.HostOf(url); if (h == "") return null;
            var p = PathFor(h); try { return File.Exists(p) ? File.ReadAllBytes(p) : null; } catch { return null; }
        }

        public static BitmapSource Get(string url)
        {
            var h = Omnibox.HostOf(url); if (h == "" || url.StartsWith("starzline:")) return null;
            if (cache.TryGetValue(h, out var img)) return img;
            var b = Bytes(url); return b == null ? null : Remember(h, Decode(b));
        }

        static BitmapSource Remember(string h, BitmapSource img)
        {
            if (img == null) return null;
            if (!cache.ContainsKey(h)) order.Enqueue(h);
            cache[h] = img;
            while (order.Count > 150) cache.Remove(order.Dequeue());
            return img;
        }

        public static BitmapSource Decode(byte[] png)
        {
            try
            {
                var b = new BitmapImage(); b.BeginInit(); b.CacheOption = BitmapCacheOption.OnLoad; b.DecodePixelWidth = 32;
                b.StreamSource = new MemoryStream(png); b.EndInit(); b.Freeze(); return b;
            }
            catch { return null; }
        }

        public static BitmapSource Store(string url, byte[] png)
        {
            var h = Omnibox.HostOf(url); var img = Decode(png); if (h == "" || img == null) return img;
            try { File.WriteAllBytes(PathFor(h), png); } catch { }
            return Remember(h, img);
        }

        public static void Clear()
        {
            cache.Clear(); order.Clear();
            foreach (var f in Directory.GetFiles(AppPaths.Favicons)) try { File.Delete(f); } catch { }
        }
    }
}
