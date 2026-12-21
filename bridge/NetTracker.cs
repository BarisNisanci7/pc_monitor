using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Net;
using System.Net.NetworkInformation;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Diagnostics.Tracing;
using Microsoft.Diagnostics.Tracing.Session;

namespace PcmBridge
{
    /// <summary>
    /// Per-process network traffic from the Microsoft-Windows-Kernel-Network ETW provider
    /// (TCP / UDP send and receive, IPv4 and IPv6). Needs an elevated process to open the session.
    /// Loopback traffic is left out. For each process the busiest remote endpoint is kept, so the
    /// app can ping a game's server.
    /// </summary>
    internal sealed class NetTracker : IDisposable
    {
        private static readonly Guid KernelNetwork = new Guid("7DD42A49-5329-4832-8DFD-43D979153A88");
        private static readonly Guid KernelProcess = new Guid("22FB2CD6-0E7B-422B-A0C7-2FAD1FD0E716");
        private readonly DnsNames _dns = new DnsNames();
        private const int MaxStarted = 4096;
        private readonly Dictionary<int, string> _started = new Dictionary<int, string>();
        private Dictionary<string, string> _devices;
        private const string SessionName = "PcmBridgeNet";
        // TCP send / receive, UDP send / receive; IPv4 then IPv6.
        private static readonly int[] Ids = { 10, 11, 42, 43, 26, 27, 58, 59 };
        private const int MaxRemotesPerProc = 512;
        private const int MaxConnsSent = 60; // per process, keeps a torrent client from bloating each poll
        private const double RemoteKeepMs = 60000;

        private sealed class Remote
        {
            public string Addr;
            public int Port;
            public bool Udp;
            public bool Public;
            public long Window;
            public double Score;
            public long Rx, Tx, RxTotal, TxTotal;
            public double LastSeen;
            public string Host;
            public bool HostOwn; // looked up by this very process: final
        }

        private sealed class Proc
        {
            public long Rx, Tx, RxTotal, TxTotal;
            public readonly Dictionary<string, Remote> Remotes = new Dictionary<string, Remote>();
            public string Name, Path;
            public double LastSeen;
        }

        /// <summary>One remote endpoint of a process that had traffic within the last minute.</summary>
        public sealed class Conn
        {
            public string Addr, Host, Proto;
            public int Port;
            public bool Public;
            public float RxBps, TxBps;
            public long RxTotal, TxTotal;
        }

        public sealed class Entry
        {
            public int Pid;
            public string Name, Path;
            public float RxBps, TxBps;
            public long RxTotal, TxTotal;
            public int Connections;
            public string Remote, RemoteHost;
            public int RemotePort;
            public string Proto;
            /// <summary>Largest first, at most MaxConnsSent; ConnsTotal is the full count.</summary>
            public List<Conn> Conns;
            public int ConnsTotal;
        }

        private readonly object _lock = new object();
        private readonly Dictionary<int, Proc> _procs = new Dictionary<int, Proc>();
        private readonly Stopwatch _clock = Stopwatch.StartNew();
        private HashSet<string> _local = new HashSet<string>();
        private double _localAt = -1e9;
        private double _lastPollMs;
        private TraceEventSession _session;

        public bool Available { get; private set; }
        public string Error { get; private set; }

        public NetTracker(bool elevated)
        {
            if (!elevated)
            {
                Error = "Uygulama başına ağ trafiği yönetici izni gerektirir";
                return;
            }
            try
            {
                RefreshLocal();
                _session = new TraceEventSession(SessionName) { StopOnDispose = true };
                _session.EnableProvider(KernelNetwork, TraceEventLevel.Informational, 0x30,
                    new TraceEventProviderOptions { EventIDsToEnable = new List<int>(Ids) });
                // Process starts give names to processes that exit before their traffic is seen
                // (ETW hands events over about a second late).
                try
                {
                    _session.EnableProvider(KernelProcess, TraceEventLevel.Informational, 0x10,
                        new TraceEventProviderOptions { EventIDsToEnable = new List<int> { 1 } });
                }
                catch { /* names of short-lived processes stay unknown */ }
                try
                {
                    _session.EnableProvider(DnsNames.Provider, TraceEventLevel.Informational, ulong.MaxValue,
                        new TraceEventProviderOptions { EventIDsToEnable = new List<int> { DnsNames.QueryCompleted } });
                }
                catch { /* addresses stay without new names */ }
                _dns.Seed();
                _session.Source.AllEvents += OnEvent;
                var thread = new System.Threading.Thread(() =>
                {
                    try { _session.Source.Process(); } catch { /* session closed */ }
                })
                { IsBackground = true, Name = "etw-net" };
                thread.Start();
                Available = true;
            }
            catch (Exception ex)
            {
                Error = "Ağ izleme oturumu açılamadı: " + ex.Message;
                Available = false;
            }
        }

        private void RefreshLocal()
        {
            var set = new HashSet<string>();
            try
            {
                foreach (NetworkInterface ni in NetworkInterface.GetAllNetworkInterfaces())
                {
                    foreach (UnicastIPAddressInformation a in ni.GetIPProperties().UnicastAddresses)
                    {
                        IPAddress ip = a.Address;
                        if (ip.IsIPv6LinkLocal) ip = new IPAddress(ip.GetAddressBytes()); // drop the scope id
                        set.Add(ip.ToString());
                    }
                }
            }
            catch { }
            lock (_lock) _local = set;
            _localAt = _clock.Elapsed.TotalMilliseconds;
        }

        /// <summary>Not routed on the internet: loopback, private, link-local, CGNAT, multicast.</summary>
        internal static bool IsPublic(IPAddress ip)
        {
            if (IPAddress.IsLoopback(ip) || ip.Equals(IPAddress.Any) || ip.Equals(IPAddress.IPv6Any)) return false;
            byte[] b = ip.GetAddressBytes();
            if (b.Length == 4)
            {
                if (b[0] == 10 || b[0] == 0 || b[0] >= 224) return false;
                if (b[0] == 172 && b[1] >= 16 && b[1] <= 31) return false;
                if (b[0] == 192 && b[1] == 168) return false;
                if (b[0] == 169 && b[1] == 254) return false;
                if (b[0] == 100 && b[1] >= 64 && b[1] <= 127) return false;
                return true;
            }
            if (ip.IsIPv6LinkLocal || ip.IsIPv6SiteLocal || ip.IsIPv6Multicast) return false;
            if ((b[0] & 0xFE) == 0xFC) return false; // unique local fc00::/7
            if (ip.IsIPv4MappedToIPv6) return IsPublic(ip.MapToIPv4());
            return true;
        }

        private static readonly byte[] DevicePrefix = Encoding.Unicode.GetBytes("\\Device\\");

        /// <summary>
        /// ProcessStart (event 1): ProcessID is the first field in every version; the layout after
        /// it changes between versions (sequence numbers, token, SID), so the image name is found
        /// as the UTF-16 "\Device\…" string rather than by offset.
        /// </summary>
        private void OnProcessEvent(TraceEvent e)
        {
            try
            {
                byte[] d = e.EventData();
                if (d == null || d.Length < 4 + DevicePrefix.Length) return;
                int pid = BitConverter.ToInt32(d, 0);
                int at = -1;
                for (int i = 4; i + DevicePrefix.Length <= d.Length && at < 0; i += 2)
                {
                    int k = 0;
                    while (k < DevicePrefix.Length && d[i + k] == DevicePrefix[k]) k++;
                    if (k == DevicePrefix.Length) at = i;
                }
                if (at < 0) return;
                int end = at;
                while (end + 1 < d.Length && (d[end] != 0 || d[end + 1] != 0)) end += 2;
                string image = Encoding.Unicode.GetString(d, at, end - at);
                lock (_lock)
                {
                    if (_started.Count >= MaxStarted) _started.Clear();
                    _started[pid] = image;
                }
            }
            catch { }
        }

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
        private static extern uint QueryDosDevice(string device, StringBuilder target, int max);

        /// <summary>"\Device\HarddiskVolume3\x\y.exe" → "C:\x\y.exe" (null if no drive matches).</summary>
        private string DosPath(string nt)
        {
            if (nt.Length > 2 && nt[1] == ':') return nt;
            if (_devices == null)
            {
                _devices = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                for (char c = 'A'; c <= 'Z'; c++)
                {
                    var sb = new StringBuilder(512);
                    if (QueryDosDevice(c + ":", sb, sb.Capacity) != 0) _devices[sb.ToString()] = c + ":";
                }
            }
            foreach (var kv in _devices)
                if (nt.StartsWith(kv.Key + "\\", StringComparison.OrdinalIgnoreCase)) return kv.Value + nt.Substring(kv.Key.Length);
            return null;
        }

        private void OnEvent(TraceEvent e)
        {
            if (e.ProviderGuid == KernelProcess)
            {
                if ((int)e.ID == 1) OnProcessEvent(e);
                return;
            }
            if (e.ProviderGuid == DnsNames.Provider)
            {
                try { if ((int)e.ID == DnsNames.QueryCompleted) _dns.OnEvent(e.ProcessID, e.EventData()); } catch { }
                return;
            }
            if (e.ProviderGuid != KernelNetwork) return;
            int id = (int)e.ID;
            bool v6 = id == 26 || id == 27 || id == 58 || id == 59;
            bool send = id == 10 || id == 42 || id == 26 || id == 58;
            bool udp = id == 42 || id == 43 || id == 58 || id == 59;
            if (Array.IndexOf(Ids, id) < 0) return;
            byte[] d;
            try { d = e.EventData(); } catch { return; }
            int alen = v6 ? 16 : 4;
            if (d == null || d.Length < 8 + 2 * alen + 4) return;
            int pid = BitConverter.ToInt32(d, 0);
            long size = (uint)BitConverter.ToInt32(d, 4);
            var daddrBytes = new byte[alen];
            var saddrBytes = new byte[alen];
            Buffer.BlockCopy(d, 8, daddrBytes, 0, alen);
            Buffer.BlockCopy(d, 8 + alen, saddrBytes, 0, alen);
            int dport = (d[8 + 2 * alen] << 8) | d[9 + 2 * alen];
            int sport = (d[10 + 2 * alen] << 8) | d[11 + 2 * alen];
            var daddr = new IPAddress(daddrBytes);
            var saddr = new IPAddress(saddrBytes);
            if (IPAddress.IsLoopback(daddr) && IPAddress.IsLoopback(saddr)) return;
            if (pid < 0 || size <= 0) return;

            string ds = daddr.ToString(), ss = saddr.ToString();
            lock (_lock)
            {
                // The event text reads "from saddr to daddr" in both directions, but which side is
                // ours is decided by the local address list rather than trusting that.
                bool dLocal = _local.Contains(ds), sLocal = _local.Contains(ss);
                IPAddress remote;
                int rport;
                if (dLocal && !sLocal) { remote = saddr; rport = sport; }
                else if (sLocal && !dLocal) { remote = daddr; rport = dport; }
                else if (send) { remote = daddr; rport = dport; }
                else { remote = saddr; rport = sport; }
                if (IPAddress.IsLoopback(remote)) return;

                if (!_procs.TryGetValue(pid, out Proc p))
                {
                    p = new Proc();
                    // Named now: a short-lived process may be gone by the next poll.
                    Identify(pid, p);
                    _procs[pid] = p;
                }
                if (send) { p.Tx += size; p.TxTotal += size; }
                else { p.Rx += size; p.RxTotal += size; }
                p.LastSeen = _clock.Elapsed.TotalMilliseconds;

                string rs = remote.ToString();
                string key = (udp ? "u" : "t") + rs + "|" + rport;
                if (!p.Remotes.TryGetValue(key, out Remote r))
                {
                    if (p.Remotes.Count >= MaxRemotesPerProc) DropOldest(p);
                    r = new Remote { Addr = rs, Port = rport, Udp = udp, Public = IsPublic(remote) };
                    p.Remotes[key] = r;
                }
                r.Window += size;
                r.LastSeen = p.LastSeen;
                if (send) { r.Tx += size; r.TxTotal += size; }
                else { r.Rx += size; r.RxTotal += size; }
            }
        }

        /// <summary>Makes room for a new endpoint by forgetting the one that has been quiet longest.</summary>
        private static void DropOldest(Proc p)
        {
            string oldest = null;
            double at = double.MaxValue;
            foreach (var kv in p.Remotes)
                if (kv.Value.LastSeen < at) { at = kv.Value.LastSeen; oldest = kv.Key; }
            if (oldest != null) p.Remotes.Remove(oldest);
        }

        public List<Entry> Poll()
        {
            var result = new List<Entry>();
            if (!Available) return result;
            double now = _clock.Elapsed.TotalMilliseconds;
            if (now - _localAt > 10000) RefreshLocal();
            double secs = Math.Max(0.2, (now - _lastPollMs) / 1000.0);
            if (_lastPollMs == 0) secs = 1;
            _lastPollMs = now;
            var dead = new List<int>();
            lock (_lock)
            {
                foreach (var kv in _procs)
                {
                    Proc p = kv.Value;
                    if (now - p.LastSeen > 60000) { dead.Add(kv.Key); continue; }
                    int active = 0;
                    Remote best = null;
                    var stale = new List<string>();
                    var conns = new List<Conn>();
                    foreach (var rk in p.Remotes)
                    {
                        Remote r = rk.Value;
                        if (r.Window > 0) active++;
                        // Recent traffic dominates, but a server stays "best" through a quiet second.
                        r.Score = r.Score * 0.7 + r.Window;
                        r.Window = 0;
                        if (now - r.LastSeen > RemoteKeepMs) { stale.Add(rk.Key); continue; }
                        if (!r.HostOwn)
                        {
                            string host = _dns.Find(kv.Key, r.Addr, out bool own);
                            if (host != null && (own || r.Host == null)) { r.Host = host; r.HostOwn = own; }
                        }
                        conns.Add(new Conn
                        {
                            Addr = r.Addr,
                            Host = r.Host,
                            Port = r.Port,
                            Proto = r.Udp ? "udp" : "tcp",
                            Public = r.Public,
                            RxBps = (float)(r.Rx / secs),
                            TxBps = (float)(r.Tx / secs),
                            RxTotal = r.RxTotal,
                            TxTotal = r.TxTotal,
                        });
                        r.Rx = 0;
                        r.Tx = 0;
                        if (r.Score < 1) continue; // listed, but too quiet to be the main server
                        if (best == null || (r.Public && !best.Public) || (r.Public == best.Public && r.Score > best.Score)) best = r;
                    }
                    foreach (string k in stale) p.Remotes.Remove(k);
                    int connsTotal = conns.Count;
                    conns.Sort((a, b) => (b.RxTotal + b.TxTotal).CompareTo(a.RxTotal + a.TxTotal));
                    if (conns.Count > MaxConnsSent) conns.RemoveRange(MaxConnsSent, conns.Count - MaxConnsSent);
                    if (p.Name == null || p.Name.StartsWith("pid ")) Identify(kv.Key, p);
                    result.Add(new Entry
                    {
                        Pid = kv.Key,
                        Name = p.Name,
                        Path = p.Path,
                        RxBps = (float)(p.Rx / secs),
                        TxBps = (float)(p.Tx / secs),
                        RxTotal = p.RxTotal,
                        TxTotal = p.TxTotal,
                        Connections = active,
                        Remote = best?.Addr,
                        RemoteHost = best?.Host,
                        RemotePort = best?.Port ?? 0,
                        Proto = best == null ? null : best.Udp ? "udp" : "tcp",
                        Conns = conns,
                        ConnsTotal = connsTotal,
                    });
                    p.Rx = 0;
                    p.Tx = 0;
                }
                foreach (int pid in dead) _procs.Remove(pid);
            }
            return result;
        }

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern IntPtr OpenProcess(uint access, bool inherit, int pid);

        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        private static extern bool QueryFullProcessImageName(IntPtr process, int flags, StringBuilder name, ref int size);

        [DllImport("kernel32.dll")]
        private static extern bool CloseHandle(IntPtr h);

        private void Identify(int pid, Proc p)
        {
            if (pid == 0 || pid == 4)
            {
                p.Name = "System";
                return;
            }
            IntPtr h = OpenProcess(0x1000 /* PROCESS_QUERY_LIMITED_INFORMATION */, false, pid);
            if (h != IntPtr.Zero)
            {
                try
                {
                    var sb = new StringBuilder(1024);
                    int size = sb.Capacity;
                    if (QueryFullProcessImageName(h, 0, sb, ref size))
                    {
                        p.Path = sb.ToString(0, size);
                        p.Name = System.IO.Path.GetFileName(p.Path);
                        return;
                    }
                }
                finally { CloseHandle(h); }
            }
            // Gone already: the name from its start event, if it was seen.
            if (_started.TryGetValue(pid, out string image))
            {
                p.Path = DosPath(image);
                p.Name = System.IO.Path.GetFileName(image);
                return;
            }
            p.Name = "pid " + pid;
        }

        public void Dispose()
        {
            try { _session?.Dispose(); } catch { }
            _session = null;
            Available = false;
        }
    }
}
