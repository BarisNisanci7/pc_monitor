using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;

namespace PcmBridge
{
    /// <summary>
    /// Per-app network rules made with Windows' own tools. Both kinds are temporary by design:
    ///  - upload limit: a QoS policy in the ActiveStore (outbound only), which a restart clears;
    ///  - no internet: NetBlock's filters, which Windows deletes when this process ends.
    /// The bridge also removes everything when it exits. A limit left by a killed bridge goes on the
    /// next apply (the app's journal asks for it) or at the next restart of the PC.
    /// PowerShell takes a second or two, so applying runs on its own thread.
    /// </summary>
    internal sealed class NetRules
    {
        public const string QosPrefix = "PC Monitor - ";
        public const string FirewallGroup = "PC Monitor";
        private static readonly Regex ExeName = new Regex(@"^[\w .()+\-\[\]]{1,120}\.exe$", RegexOptions.IgnoreCase);

        public sealed class Rule
        {
            public string Kind; // "q" upload limit, "b" block
            public string App; // q: exe name
            public long Bps; // q: bits per second
            public string Path; // b: full exe path
        }

        private readonly object _lock = new object();
        private readonly bool _elevated;
        private List<Rule> _pending;
        private bool _running;
        private NetBlock _block; // only touched by the worker, and by RemoveAll at exit
        private bool _exiting;

        public bool Busy { get { lock (_lock) return _running || _pending != null; } }
        public int Applied { get; private set; }
        public string Error { get; private set; }
        public bool Touched { get; private set; }

        public NetRules(bool elevated) { _elevated = elevated; }

        /// <summary>
        /// Parses "q\texe\tbps" / "b\tpath" lines. Throws with a user-facing message on a bad line.
        /// </summary>
        public static List<Rule> Parse(string text)
        {
            var rules = new List<Rule>();
            string windir = Environment.GetFolderPath(Environment.SpecialFolder.Windows).TrimEnd('\\') + "\\";
            string self = Process.GetCurrentProcess().MainModule?.FileName ?? "";
            foreach (string raw in text.Split('\n'))
            {
                string line = raw.TrimEnd('\r');
                if (line.Length == 0) continue;
                string[] f = line.Split('\t');
                if (f[0] == "q" && f.Length == 3)
                {
                    if (!ExeName.IsMatch(f[1])) throw new ArgumentException("Geçersiz uygulama adı: " + f[1]);
                    if (!long.TryParse(f[2], out long bps) || bps < 8000 || bps > 10_000_000_000) throw new ArgumentException("Geçersiz hız sınırı");
                    rules.Add(new Rule { Kind = "q", App = f[1], Bps = bps });
                }
                else if (f[0] == "b" && f.Length == 2)
                {
                    string p = f[1];
                    if (!System.IO.Path.IsPathRooted(p) || !p.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) || !File.Exists(p))
                        throw new ArgumentException("Uygulama dosyası bulunamadı: " + p);
                    string full = System.IO.Path.GetFullPath(p);
                    if (full.StartsWith(windir, StringComparison.OrdinalIgnoreCase)) throw new ArgumentException("Windows bileşenlerinin interneti kesilemez");
                    if (string.Equals(full, self, StringComparison.OrdinalIgnoreCase)) throw new ArgumentException("Köprünün interneti kesilemez");
                    rules.Add(new Rule { Kind = "b", Path = full });
                }
                else throw new ArgumentException("Geçersiz kural satırı");
            }
            return rules;
        }

        private static string Q(string s) => "'" + s.Replace("'", "''") + "'";

        /// <summary>The PowerShell that removes ours and adds the given upload limits (pure; unit-checked by hand).</summary>
        public static string Script(List<Rule> rules)
        {
            var sb = new StringBuilder();
            // Before any cmdlet: PowerShell also loads modules from the user's own folder, where any
            // program could leave one, and this script runs as administrator.
            sb.AppendLine("$env:PSModulePath = $PSHOME + '\\Modules'");
            sb.AppendLine("[Console]::OutputEncoding = [Text.Encoding]::UTF8; $ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'");
            // The stored policies and firewall rules were made by the first version of this feature.
            sb.AppendLine("try { Get-NetQosPolicy -ErrorAction SilentlyContinue | Where-Object { $_.Name -like " + Q(QosPrefix + "*") + " } | Remove-NetQosPolicy -Confirm:$false } catch { Write-Output ('ERR ' + $_.Exception.Message) }");
            sb.AppendLine("try { Get-NetQosPolicy -PolicyStore ActiveStore -ErrorAction SilentlyContinue | Where-Object { $_.Name -like " + Q(QosPrefix + "*") + " } | Remove-NetQosPolicy -PolicyStore ActiveStore -Confirm:$false } catch { Write-Output ('ERR ' + $_.Exception.Message) }");
            sb.AppendLine("try { Get-NetFirewallRule -Group " + Q(FirewallGroup) + " -ErrorAction SilentlyContinue | Remove-NetFirewallRule } catch { Write-Output ('ERR ' + $_.Exception.Message) }");
            foreach (Rule r in rules)
            {
                if (r.Kind != "q") continue;
                sb.AppendLine("try { New-NetQosPolicy -Name " + Q(QosPrefix + r.App) + " -PolicyStore ActiveStore -AppPathNameMatchCondition " + Q(r.App)
                    + " -ThrottleRateActionBitsPerSecond " + r.Bps + " -Confirm:$false | Out-Null; Write-Output 'OK' } catch { Write-Output ('ERR ' + " + Q(r.App + ": ") + " + $_.Exception.Message) }");
            }
            return sb.ToString();
        }

        /// <summary>Queues the wanted set; the newest request wins if one is already running.</summary>
        public void Apply(List<Rule> rules)
        {
            if (!_elevated) throw new InvalidOperationException("Ağ kuralları için köprünün yönetici olarak çalışması gerekir");
            lock (_lock)
            {
                _pending = rules;
                if (_running) return;
                _running = true;
            }
            var t = new Thread(Worker) { IsBackground = true, Name = "net-rules" };
            t.Start();
        }

        private void Worker()
        {
            while (true)
            {
                List<Rule> next;
                lock (_lock)
                {
                    next = _pending;
                    _pending = null;
                    if (next == null)
                    {
                        _running = false;
                        return;
                    }
                }
                Run(next, 60000);
            }
        }

        private void Run(List<Rule> rules, int timeoutMs)
        {
            Touched = true;
            int ok = 0;
            var errors = new List<string>();
            try
            {
                ok += SetBlocked(rules);
            }
            catch (Exception ex)
            {
                errors.Add("İnternet kesilemedi: " + ex.Message);
            }
            try
            {
                string output = PowerShell(Script(rules), timeoutMs);
                foreach (string line in output.Split('\n'))
                {
                    string l = line.Trim();
                    if (l == "OK") ok++;
                    else if (l.StartsWith("ERR ")) errors.Add(l.Substring(4));
                }
            }
            catch (Exception ex)
            {
                errors.Add("Ağ kuralları uygulanamadı: " + ex.Message);
            }
            Applied = ok;
            Error = errors.Count > 0 ? string.Join("; ", errors) : null;
        }

        /// <summary>Swaps the block filters: the new session opens before the old one closes.</summary>
        private int SetBlocked(List<Rule> rules)
        {
            var paths = new List<string>();
            foreach (Rule r in rules) if (r.Kind == "b") paths.Add(r.Path);
            NetBlock next = paths.Count > 0 ? new NetBlock(paths) : null;
            NetBlock old;
            lock (_lock)
            {
                if (_exiting)
                {
                    next?.Dispose();
                    return 0;
                }
                old = _block;
                _block = next;
            }
            old?.Dispose();
            return paths.Count;
        }

        /// <summary>Removes every rule we made; waits (bridge exit).</summary>
        public void RemoveAll()
        {
            if (!_elevated || !Touched) return;
            lock (_lock)
            {
                _exiting = true;
                _block?.Dispose();
                _block = null;
            }
            try { PowerShell(Script(new List<Rule>()), 15000); } catch { }
        }

        private static string PowerShell(string script, int timeoutMs)
        {
            string encoded = Convert.ToBase64String(Encoding.Unicode.GetBytes(script));
            var psi = new ProcessStartInfo
            {
                FileName = System.IO.Path.Combine(Environment.SystemDirectory, @"WindowsPowerShell\v1.0\powershell.exe"),
                Arguments = "-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand " + encoded,
                UseShellExecute = false,
                CreateNoWindow = true,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                StandardOutputEncoding = Encoding.UTF8,
            };
            using (var p = Process.Start(psi))
            {
                var err = p.StandardError.ReadToEndAsync();
                var outp = p.StandardOutput.ReadToEndAsync();
                if (!p.WaitForExit(timeoutMs))
                {
                    try { p.Kill(); } catch { }
                    throw new TimeoutException("PowerShell yanıt vermedi");
                }
                string output = outp.Result;
                string e = err.Result.Trim();
                if (p.ExitCode != 0 && e.Length > 0) throw new InvalidOperationException(e.Split('\n')[0]);
                return output;
            }
        }
    }
}
