using System;
using System.Collections.Generic;
using System.Management;
using System.Net;
using System.Text;
using System.Threading;

namespace PcmBridge
{
    /// <summary>
    /// Which name an address was looked up by, from Windows' DNS client: its cache at startup, then
    /// its "query completed" events. Kept in memory only. Programs with their own encrypted DNS
    /// never ask Windows, so their addresses stay nameless. One server can host many names; the
    /// program's own lookup wins, another program's is the fallback.
    /// </summary>
    internal sealed class DnsNames
    {
        public static readonly Guid Provider = new Guid("1C95126E-7EEA-49A9-A3FE-A378B03DDB4D");
        public const int QueryCompleted = 3008;
        private const int MaxNames = 8192;

        private readonly object _lock = new object();
        private readonly Dictionary<string, string> _names = new Dictionary<string, string>(); // "ip" and "pid|ip"
        private readonly Queue<string> _order = new Queue<string>();

        /// <summary>Reads the DNS cache in the background, for connections older than the bridge.</summary>
        public void Seed()
        {
            new Thread(() =>
            {
                try
                {
                    using (var search = new ManagementObjectSearcher(@"root\StandardCimv2", "SELECT Entry, Data FROM MSFT_DNSClientCache WHERE Type = 1 OR Type = 28"))
                    using (ManagementObjectCollection rows = search.Get())
                    {
                        foreach (ManagementBaseObject row in rows)
                            using (row)
                                if (TryAddress(row["Data"] as string, out string ip)) Add(ip, row["Entry"] as string, false);
                    }
                }
                catch { /* only names seen from now on */ }
            })
            { IsBackground = true, Name = "dns-seed" }.Start();
        }

        /// <summary>Event 3008: QueryName, QueryType (u32), QueryOptions (u64), QueryStatus (u32), QueryResults.</summary>
        public void OnEvent(int pid, byte[] d)
        {
            int at = 0;
            string name = ReadString(d, ref at);
            at += 16;
            string results = ReadString(d, ref at);
            if (string.IsNullOrEmpty(name) || string.IsNullOrEmpty(results)) return;
            // "type:  5 alias.example;::ffff:192.0.2.1;"
            foreach (string part in results.Split(';'))
            {
                if (!TryAddress(part, out string ip)) continue;
                Add(ip, name, true);
                Add(pid + "|" + ip, name, true);
            }
        }

        /// <summary>The name for an address, or null. own = this process looked it up itself.</summary>
        public string Find(int pid, string addr, out bool own)
        {
            own = false;
            if (!TryAddress(addr, out string ip)) return null;
            lock (_lock)
            {
                if (_names.TryGetValue(pid + "|" + ip, out string name)) { own = true; return name; }
                return _names.TryGetValue(ip, out name) ? name : null;
            }
        }

        private void Add(string key, string name, bool replace)
        {
            if (string.IsNullOrEmpty(name)) return;
            name = name.TrimEnd('.');
            if (name.Length == 0 || IPAddress.TryParse(name, out _)) return;
            lock (_lock)
            {
                if (_names.ContainsKey(key))
                {
                    if (replace) _names[key] = name;
                    return;
                }
                if (_order.Count >= MaxNames) _names.Remove(_order.Dequeue());
                _names[key] = name;
                _order.Enqueue(key);
            }
        }

        /// <summary>Canonical text of an address; IPv4 wrapped in IPv6 becomes plain IPv4.</summary>
        private static bool TryAddress(string s, out string ip)
        {
            ip = null;
            s = s?.Trim();
            // A bare number would parse as an address.
            if (string.IsNullOrEmpty(s) || s.IndexOfAny(new[] { '.', ':' }) < 0 || !IPAddress.TryParse(s, out IPAddress a)) return false;
            ip = (a.IsIPv4MappedToIPv6 ? a.MapToIPv4() : a).ToString();
            return true;
        }

        private static string ReadString(byte[] d, ref int at)
        {
            int end = at;
            while (end + 1 < d.Length && (d[end] != 0 || d[end + 1] != 0)) end += 2;
            string s = at < end ? Encoding.Unicode.GetString(d, at, end - at) : "";
            at = end + 2;
            return s;
        }
    }
}
