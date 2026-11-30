using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Threading;
using Microsoft.Diagnostics.Tracing;
using Microsoft.Diagnostics.Tracing.Session;

namespace PcmBridge
{
    /// <summary>
    /// Frame-time capture from ETW present events (DXGI Present::Start and D3D9 Present::Start),
    /// the same events PresentMon keys on. Needs an elevated process to open the session.
    /// </summary>
    internal sealed class FpsTracker : IDisposable
    {
        private static readonly Guid Dxgi = new Guid("CA11C036-0102-4A2D-A6AD-F03CFED5D3C9");
        private static readonly Guid D3D9 = new Guid("783ACA0A-790E-4D7F-8451-AA850511C6B9");
        private const string SessionName = "PcmBridgeFps";

        private sealed class Proc
        {
            public double LastTs;
            public List<float> Pending = new List<float>(512);
            public string Name;
            public double LastSeen;
        }

        public sealed class Entry
        {
            public int Pid;
            public string Name;
            public float Fps;
            public float[] Frames;
        }

        private readonly object _lock = new object();
        private readonly Dictionary<int, Proc> _procs = new Dictionary<int, Proc>();
        private readonly Stopwatch _clock = Stopwatch.StartNew();
        private TraceEventSession _session;
        private double _lastPollMs;

        public bool Available { get; private set; }
        public string Error { get; private set; }

        public FpsTracker(bool elevated)
        {
            if (!elevated)
            {
                Error = "FPS ölçümü yönetici izni gerektirir";
                return;
            }
            try
            {
                _session = new TraceEventSession(SessionName) { StopOnDispose = true };
                _session.EnableProvider(Dxgi, TraceEventLevel.Informational, 0,
                    new TraceEventProviderOptions { EventIDsToEnable = new List<int> { 42 } });
                _session.EnableProvider(D3D9, TraceEventLevel.Informational, 0,
                    new TraceEventProviderOptions { EventIDsToEnable = new List<int> { 1 } });
                _session.Source.Dynamic.All += OnEvent;
                var thread = new Thread(() =>
                {
                    try { _session.Source.Process(); } catch { /* session closed */ }
                })
                { IsBackground = true, Name = "etw" };
                thread.Start();
                Available = true;
            }
            catch (Exception ex)
            {
                Error = "ETW oturumu açılamadı: " + ex.Message;
                Available = false;
            }
        }

        private void OnEvent(TraceEvent e)
        {
            int id = (int)e.ID;
            bool present = (e.ProviderGuid == Dxgi && id == 42) || (e.ProviderGuid == D3D9 && id == 1);
            if (!present || e.ProcessID <= 0) return;
            double ts = e.TimeStampRelativeMSec;
            lock (_lock)
            {
                if (!_procs.TryGetValue(e.ProcessID, out Proc p))
                {
                    p = new Proc { LastTs = ts };
                    _procs[e.ProcessID] = p;
                }
                else
                {
                    double dt = ts - p.LastTs;
                    p.LastTs = ts;
                    // A gap over 2 s is a pause / alt-tab, not a frame.
                    if (dt > 0 && dt < 2000 && p.Pending.Count < 20000) p.Pending.Add((float)dt);
                }
                p.LastSeen = _clock.Elapsed.TotalMilliseconds;
            }
        }

        public List<Entry> Poll()
        {
            var result = new List<Entry>();
            if (!Available) return result;
            double now = _clock.Elapsed.TotalMilliseconds;
            double window = Math.Max(1, now - _lastPollMs);
            _lastPollMs = now;
            var dead = new List<int>();
            lock (_lock)
            {
                foreach (var kv in _procs)
                {
                    Proc p = kv.Value;
                    if (now - p.LastSeen > 5000) { dead.Add(kv.Key); continue; }
                    if (p.Pending.Count == 0) continue;
                    float sum = 0;
                    foreach (float f in p.Pending) sum += f;
                    // Rate over the frames actually seen keeps the number stable when polls jitter.
                    float fps = sum > 0 ? p.Pending.Count * 1000f / (float)Math.Max(sum, window * 0.5) : 0;
                    if (p.Name == null) p.Name = ProcessName(kv.Key);
                    result.Add(new Entry { Pid = kv.Key, Name = p.Name, Fps = fps, Frames = p.Pending.ToArray() });
                    p.Pending.Clear();
                }
                foreach (int pid in dead) _procs.Remove(pid);
            }
            return result;
        }

        private static string ProcessName(int pid)
        {
            try
            {
                using (var proc = Process.GetProcessById(pid)) return proc.ProcessName + ".exe";
            }
            catch { return "pid " + pid; }
        }

        public void Dispose()
        {
            try { _session?.Dispose(); } catch { }
            _session = null;
            Available = false;
        }
    }
}
