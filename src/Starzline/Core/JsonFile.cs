using System;
using System.IO;
using System.Text;
using System.Windows.Threading;
using Newtonsoft.Json;

namespace Starzline.Core
{
    /// <summary>A JSON file that saves itself shortly after the last change, and never leaves a half-written file behind.</summary>
    sealed class JsonFile<T> where T : class, new()
    {
        // Replace, or saved lists would be appended to the default ones
        static readonly JsonSerializerSettings Options = new JsonSerializerSettings { ObjectCreationHandling = ObjectCreationHandling.Replace };
        readonly string path;
        readonly DispatcherTimer timer;
        public T Value { get; private set; }
        /// <summary>Runs just before each write, to bring Value up to date.</summary>
        public Action BeforeSave;

        public JsonFile(string path, int delayMs = 800)
        {
            this.path = path;
            Value = Read(path) ?? Read(path + ".bak") ?? new T();
            timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(delayMs) };
            timer.Tick += (s, e) => Flush();
        }

        static T Read(string p)
        {
            try { return File.Exists(p) ? JsonConvert.DeserializeObject<T>(File.ReadAllText(p, Encoding.UTF8), Options) : null; }
            catch (Exception ex) { Log.Error("Reading " + Path.GetFileName(p), ex); return null; }
        }

        public void Changed() { if (!timer.IsEnabled) timer.Start(); }

        public void Flush()
        {
            timer.Stop();
            try
            {
                BeforeSave?.Invoke();
                var tmp = path + ".tmp";
                File.WriteAllText(tmp, JsonConvert.SerializeObject(Value), new UTF8Encoding(false));
                if (File.Exists(path)) File.Replace(tmp, path, path + ".bak"); else File.Move(tmp, path);
            }
            catch (Exception ex) { Log.Error("Saving " + Path.GetFileName(path), ex); }
        }
    }
}
