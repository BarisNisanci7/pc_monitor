using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Net.Sockets;
using System.Security.Principal;
using System.Text;
using System.Threading;
using LibreHardwareMonitor.Hardware;

namespace PcmBridge
{
    /// <summary>
    /// Helper process for PC Monitor: LibreHardwareMonitor sensors, fan control and ETW frame
    /// times. Connects back to the app on loopback and answers one JSON line per command:
    ///   poll | set &lt;controlId&gt; &lt;percent&gt; | auto &lt;controlId&gt; | ec on|off | quit
    /// Every fan is handed back to automatic control when the app goes away.
    /// </summary>
    internal static class Program
    {
        private static Computer _computer;
        private static UniwillEc _ec;
        private static RgbFusion2 _fusion;
        private static ClevoDchu _clevo;
        private static MysticLight _msi;
        private static AmdPmTable _pm;
        private static IntelPowerLimits _intel;
        private static FpsTracker _fps;
        private static NetTracker _net;
        private static NetRules _rules;
        private static bool _elevated;
        private static int _pollCount;
        private static string _lhmError;
        private static readonly Dictionary<string, ISensor> Controls = new Dictionary<string, ISensor>();
        private static readonly HashSet<string> Manual = new HashSet<string>();
        private static int _cleaned;

        private static int Main(string[] args)
        {
            int port = 0, parent = 0;
            string token = "";
            for (int i = 0; i + 1 < args.Length; i++)
            {
                if (args[i] == "--connect") int.TryParse(args[i + 1], out port);
                else if (args[i] == "--token") token = args[i + 1];
                else if (args[i] == "--parent") int.TryParse(args[i + 1], out parent);
            }
            if (port == 0) return 2;

            _elevated = new WindowsPrincipal(WindowsIdentity.GetCurrent()).IsInRole(WindowsBuiltInRole.Administrator);
            AppDomain.CurrentDomain.ProcessExit += (s, e) => Cleanup();
            AppDomain.CurrentDomain.UnhandledException += (s, e) => Cleanup();

            try
            {
                using (var client = new TcpClient())
                {
                    client.NoDelay = true;
                    client.Connect("127.0.0.1", port);
                    var stream = client.GetStream();
                    var reader = new StreamReader(stream, new UTF8Encoding(false));
                    var writer = new StreamWriter(stream, new UTF8Encoding(false)) { NewLine = "\n", AutoFlush = true };
                    WatchParent(parent, client);
                    // Hello only once the hardware is open: Init can take many seconds on a busy
                    // laptop (sensor library, EC, PawnIO modules, HID scans, ETW), and the app gives
                    // each command a short timeout but waits much longer for the hello.
                    Init();
                    bool light = OpenLightLine(port, token);
                    writer.WriteLine("hello " + token + " " + (_elevated ? "1" : "0") + (light ? " light" : ""));
                    Serve(reader, writer, Handle);
                }
            }
            catch
            {
                // Connection lost: fall through to cleanup.
            }
            finally
            {
                Cleanup();
            }
            return 0;
        }

        /// <summary>Answers commands, one line each, until the other side closes or a handler returns null.</summary>
        private static void Serve(StreamReader reader, StreamWriter writer, Func<string, string> handle)
        {
            string line;
            while ((line = reader.ReadLine()) != null)
            {
                string reply;
                try { reply = handle(line.Trim()); }
                catch (Exception ex) { reply = Json.Error(ex.Message); }
                if (reply == null) break;
                writer.WriteLine(reply);
            }
        }

        /// <summary>
        /// Opens a second connection that only takes lighting commands, on its own thread: a sensor
        /// read holds the main one for 60 ms or more every second, which shows in a colour fade.
        /// Only for lights that are a USB device of their own; laptop keyboards share the EC with
        /// the sensors and stay on the main connection.
        /// </summary>
        private static bool OpenLightLine(int port, string token)
        {
            if (_ec.Detected || (_clevo != null && _clevo.Detected)) return false;
            if (!_fusion.Supported && (_msi == null || !_msi.Supported)) return false;
            var client = new TcpClient();
            try
            {
                client.NoDelay = true;
                client.Connect("127.0.0.1", port);
                var stream = client.GetStream();
                var reader = new StreamReader(stream, new UTF8Encoding(false));
                var writer = new StreamWriter(stream, new UTF8Encoding(false)) { NewLine = "\n", AutoFlush = true };
                writer.WriteLine("light " + token);
                new Thread(() =>
                {
                    try { Serve(reader, writer, s => s.StartsWith("rgb", StringComparison.Ordinal) ? Handle(s) : Json.Error("bilinmeyen komut: " + s)); }
                    catch { } // connection lost: the app falls back to the main one
                    finally { client.Close(); }
                })
                { IsBackground = true, Name = "lighting" }.Start();
                return true;
            }
            catch { client.Close(); return false; }
        }

        private static void WatchParent(int pid, TcpClient client)
        {
            if (pid <= 0) return;
            var t = new Thread(() =>
            {
                try
                {
                    using (var p = Process.GetProcessById(pid)) p.WaitForExit();
                }
                catch { }
                Cleanup();
                try { client.Close(); } catch { }
                Environment.Exit(0);
            })
            { IsBackground = true, Name = "parent-watch" };
            t.Start();
        }

        private static void Init()
        {
            try
            {
                _computer = new Computer
                {
                    IsCpuEnabled = true,
                    IsGpuEnabled = true,
                    IsMotherboardEnabled = true,
                    IsMemoryEnabled = true,
                    IsStorageEnabled = true,
                    IsControllerEnabled = true,
                    IsBatteryEnabled = true,
                    IsPsuEnabled = true,
                    IsNetworkEnabled = false,
                };
                _computer.Open();
            }
            catch (Exception ex)
            {
                _lhmError = "Sensör kütüphanesi açılamadı: " + ex.Message;
                _computer = null;
            }
            _ec = new UniwillEc(_elevated);
            if (!_ec.Detected) _clevo = new ClevoDchu();
            _fusion = new RgbFusion2();
            if (!_fusion.Supported) _msi = new MysticLight();
            _pm = new AmdPmTable(_elevated);
            if (!_pm.Supported) _intel = new IntelPowerLimits(_elevated);
            _fps = new FpsTracker(_elevated);
            _net = new NetTracker(_elevated);
            _rules = new NetRules(_elevated);
        }

        private static void Cleanup()
        {
            if (Interlocked.Exchange(ref _cleaned, 1) != 0) return;
            try
            {
                foreach (var kv in Controls)
                {
                    if (Manual.Contains(kv.Key)) { try { kv.Value.Control?.SetDefault(); } catch { } }
                }
            }
            catch { }
            try { _ec?.Close(); } catch { }
            try { _clevo?.Close(); } catch { }
            try { _fusion?.Close(); } catch { }
            try { _msi?.Close(); } catch { }
            try { _pm?.Close(); } catch { }
            try { _intel?.Close(); } catch { }
            try { _fps?.Dispose(); } catch { }
            try { _net?.Dispose(); } catch { }
            try { _rules?.RemoveAll(); } catch { }
            try { _computer?.Close(); } catch { }
        }

        private static string Handle(string line)
        {
            string[] p = line.Split(new[] { ' ' }, StringSplitOptions.RemoveEmptyEntries);
            if (p.Length == 0) return Json.Error("boş komut");
            switch (p[0])
            {
                case "poll":
                    return Poll();
                case "quit":
                    return null;
                case "ec":
                    if (p.Length < 2) return Json.Error("ec on|off");
                    if (_clevo != null && _clevo.Detected) _clevo.SetEnabled(p[1] == "on");
                    else _ec.SetEnabled(p[1] == "on");
                    return Json.Ok();
                case "rgb":
                {
                    if (p.Length < 6) return Json.Error("rgb <r> <g> <b> <parlaklık> <gökkuşağı 0|1> [hız 1-5]");
                    int[] v = new int[4];
                    for (int i = 0; i < 4; i++)
                        if (!int.TryParse(p[i + 1], NumberStyles.Integer, CultureInfo.InvariantCulture, out v[i])) return Json.Error("geçersiz sayı");
                    // Only the colour cycle has a speed here, and only on controllers that take one.
                    int speed = 3;
                    if (p.Length > 6 && !int.TryParse(p[6], NumberStyles.Integer, CultureInfo.InvariantCulture, out speed)) return Json.Error("geçersiz sayı");
                    speed = Math.Max(1, Math.Min(5, speed));
                    if (_ec != null && _ec.RgbSupported) _ec.SetRgb(v[0], v[1], v[2], v[3], p[5] == "1");
                    else if (_clevo != null && _clevo.RgbSupported) _clevo.SetRgb(v[0], v[1], v[2], v[3], p[5] == "1");
                    else if (_fusion != null && _fusion.Supported) _fusion.Set(v[0], v[1], v[2], v[3], p[5] == "1", speed);
                    else if (_msi != null && _msi.Supported) _msi.Set(v[0], v[1], v[2], v[3], p[5] == "1", speed);
                    else return Json.Error(_msi?.Message ?? "Desteklenen bir aydınlatma aygıtı bulunamadı");
                    return Json.Ok();
                }
                case "rgbhold":
                    _fusion?.Hold();
                    return Json.Ok();
                case "netrules":
                {
                    // Optional base64 (UTF-8) of "q\texe\tbps" / "b\tpath" lines; none = remove all.
                    string text = p.Length > 1 ? Encoding.UTF8.GetString(Convert.FromBase64String(p[1])) : "";
                    _rules.Apply(NetRules.Parse(text));
                    return Json.Ok();
                }
                case "boost":
                    if (p.Length < 2 || p[1] != "off") return Json.Error("boost off");
                    _ec.BoostOff();
                    return Json.Ok();
                case "set":
                    if (p.Length < 3 || !float.TryParse(p[2], NumberStyles.Float, CultureInfo.InvariantCulture, out float pct))
                        return Json.Error("set <id> <yüzde>");
                    SetFan(p[1], Math.Max(0, Math.Min(100, pct)));
                    return Json.Ok();
                case "auto":
                    if (p.Length < 2) return Json.Error("auto <id>");
                    AutoFan(p[1]);
                    return Json.Ok();
                default:
                    return Json.Error("bilinmeyen komut: " + p[0]);
            }
        }

        private static void SetFan(string id, float percent)
        {
            if (id == "ec/fan1") { _ec.SetFan(0, percent); return; }
            if (id == "ec/fan2") { _ec.SetFan(1, percent); return; }
            if (id == "clevo/fan1") { _clevo.SetFan(0, percent); return; }
            if (id == "clevo/fan2") { _clevo.SetFan(1, percent); return; }
            if (!Controls.TryGetValue(id, out ISensor s) || s.Control == null)
                throw new InvalidOperationException("Fan kontrolü bulunamadı: " + id);
            float v = Math.Max(s.Control.MinSoftwareValue, Math.Min(s.Control.MaxSoftwareValue, percent));
            s.Control.SetSoftware(v);
            Manual.Add(id);
        }

        private static void AutoFan(string id)
        {
            if (id == "ec/fan1" || id == "ec/fan2") { _ec.SetAuto(); return; }
            if (id == "clevo/fan1" || id == "clevo/fan2") { _clevo.SetAuto(); return; }
            if (!Controls.TryGetValue(id, out ISensor s) || s.Control == null)
                throw new InvalidOperationException("Fan kontrolü bulunamadı: " + id);
            s.Control.SetDefault();
            Manual.Remove(id);
        }

        private static IEnumerable<IHardware> AllHardware()
        {
            if (_computer == null) yield break;
            foreach (IHardware h in _computer.Hardware)
            {
                yield return h;
                foreach (IHardware sub in h.SubHardware)
                {
                    yield return sub;
                    foreach (IHardware subsub in sub.SubHardware) yield return subsub;
                }
            }
        }

        private static string Poll()
        {
            _pollCount++;
            var j = new Json();
            j.BeginObject();

            var controlSensors = new List<ISensor>();
            var fanSensors = new List<ISensor>();
            bool cpuTempSensors = false, cpuTempValues = false;
            float? cpuLoad = null;
            j.BeginArray("sensors");
            foreach (IHardware h in AllHardware())
            {
                // SMART queries are slow; storage refreshes every 10th poll.
                bool slow = h.HardwareType == HardwareType.Storage;
                if (!slow || _pollCount % 10 == 1)
                {
                    try { h.Update(); } catch { }
                }
                foreach (ISensor s in h.Sensors)
                {
                    if (h.HardwareType == HardwareType.Cpu && s.SensorType == SensorType.Load && s.Name == "CPU Total") cpuLoad = s.Value;
                    if (h.HardwareType == HardwareType.Cpu && s.SensorType == SensorType.Temperature)
                    {
                        cpuTempSensors = true;
                        if (s.Value.HasValue) cpuTempValues = true;
                    }
                    if (s.SensorType == SensorType.Control && s.Control != null) controlSensors.Add(s);
                    if (s.SensorType == SensorType.Fan) fanSensors.Add(s);
                    j.BeginObject()
                        .Str("id", s.Identifier.ToString())
                        .Str("hardware", h.Name)
                        .Str("hardwareType", h.HardwareType.ToString())
                        .Str("name", s.Name)
                        .Str("kind", s.SensorType.ToString())
                        .Num("value", s.Value).Num("min", s.Min).Num("max", s.Max)
                        .EndObject();
                }
            }
            const string ecHw = "Dizüstü EC (Uniwill)";
            if (_ec != null && _ec.Readable)
            {
                _ec.Update();
                EcSensor(j, "ec/temp/cpu", ecHw, "CPU", "Temperature", _ec.CpuTempC);
                EcSensor(j, "ec/temp/gpu", ecHw, "GPU", "Temperature", _ec.GpuTempC);
                EcSensor(j, "ec/rpm/fan1", ecHw, "CPU Fanı", "Fan", _ec.Fan1Rpm);
                EcSensor(j, "ec/rpm/fan2", ecHw, "GPU Fanı", "Fan", _ec.Fan2Rpm);
                EcSensor(j, "ec/pwm/fan1", ecHw, "CPU Fanı", "Control", _ec.Fan1Pct);
                EcSensor(j, "ec/pwm/fan2", ecHw, "GPU Fanı", "Control", _ec.Fan2Pct);
            }
            const string clevoHw = "Dizüstü EC (Clevo)";
            if (_clevo != null && _clevo.Readable)
            {
                _clevo.Update();
                EcSensor(j, "clevo/temp/cpu", clevoHw, "CPU", "Temperature", _clevo.CpuTempC);
                EcSensor(j, "clevo/temp/gpu", clevoHw, "GPU", "Temperature", _clevo.GpuTempC);
                EcSensor(j, "clevo/pwm/fan1", clevoHw, "CPU Fanı", "Control", _clevo.Fan1Pct);
                EcSensor(j, "clevo/pwm/fan2", clevoHw, "GPU Fanı", "Control", _clevo.Fan2Pct);
            }
            j.EndArray();

            j.BeginArray("controls");
            Controls.Clear();
            foreach (ISensor s in controlSensors)
            {
                string id = s.Identifier.ToString();
                Controls[id] = s;
                ISensor tach = fanSensors.Find(f => f.Hardware == s.Hardware && f.Index == s.Index);
                j.BeginObject()
                    .Str("id", id)
                    .Str("hardware", s.Hardware.Name)
                    .Str("name", s.Name)
                    .Num("percent", s.Value)
                    .Num("rpm", tach?.Value)
                    .Str("mode", s.Control.ControlMode == ControlMode.Software ? "manual" : "auto")
                    .Str("backend", "lhm")
                    .Str("fanSensorId", tach?.Identifier.ToString())
                    .EndObject();
            }
            if (_ec != null && _ec.Readable && _ec.Enabled)
            {
                j.BeginObject().Str("id", "ec/fan1").Str("hardware", ecHw).Str("name", "CPU Fanı")
                    .Num("percent", _ec.Fan1Pct).Num("rpm", _ec.Fan1Rpm)
                    .Str("mode", _ec.Fan1Manual ? "manual" : "auto").Str("backend", "uniwill")
                    .Str("fanSensorId", "ec/rpm/fan1").EndObject();
                j.BeginObject().Str("id", "ec/fan2").Str("hardware", ecHw).Str("name", "GPU Fanı")
                    .Num("percent", _ec.Fan2Pct).Num("rpm", _ec.Fan2Rpm)
                    .Str("mode", _ec.Fan2Manual ? "manual" : "auto").Str("backend", "uniwill")
                    .Str("fanSensorId", "ec/rpm/fan2").EndObject();
            }
            if (_clevo != null && _clevo.Readable && _clevo.Enabled)
            {
                j.BeginObject().Str("id", "clevo/fan1").Str("hardware", clevoHw).Str("name", "CPU Fanı")
                    .Num("percent", _clevo.Fan1Pct).Num("rpm", null)
                    .Str("mode", _clevo.Fan1Manual ? "manual" : "auto").Str("backend", "clevo")
                    .Str("fanSensorId", "clevo/pwm/fan1").EndObject();
                j.BeginObject().Str("id", "clevo/fan2").Str("hardware", clevoHw).Str("name", "GPU Fanı")
                    .Num("percent", _clevo.Fan2Pct).Num("rpm", null)
                    .Str("mode", _clevo.Fan2Manual ? "manual" : "auto").Str("backend", "clevo")
                    .Str("fanSensorId", "clevo/pwm/fan2").EndObject();
            }
            j.EndArray();

            j.BeginArray("fps");
            if (_fps != null)
            {
                foreach (FpsTracker.Entry e in _fps.Poll())
                {
                    j.BeginObject().Int("pid", e.Pid).Str("name", e.Name).Num("fps", e.Fps);
                    j.BeginArray("frames");
                    foreach (float f in e.Frames) j.RawNumber(f);
                    j.EndArray();
                    j.EndObject();
                }
            }
            j.EndArray();

            if (_ec != null && _ec.RgbSupported)
            {
                j.BeginObject("rgb").Bool("supported", true).Str("kind", "uniwill-1zone")
                    .Int("maxBrightness", UniwillEc.KbBrightnessMax)
                    .Int("r", _ec.KbR).Int("g", _ec.KbG).Int("b", _ec.KbB)
                    .Int("brightness", _ec.KbBrightness).Bool("rainbow", _ec.KbRainbow).EndObject();
            }
            else if (_clevo != null && _clevo.RgbSupported)
            {
                j.BeginObject("rgb").Bool("supported", true).Str("kind", "clevo-3zone")
                    .Int("maxBrightness", ClevoDchu.KbBrightnessMax)
                    .Int("r", _clevo.KbR).Int("g", _clevo.KbG).Int("b", _clevo.KbB)
                    .Int("brightness", _clevo.KbBrightness).Bool("rainbow", _clevo.KbRainbow).EndObject();
            }
            else if (_fusion != null && _fusion.Supported)
            {
                j.BeginObject("rgb").Bool("supported", true).Str("kind", "rgb-fusion2")
                    .Str("product", _fusion.Product)
                    .Int("maxBrightness", RgbFusion2.BrightnessMax)
                    .Int("r", _fusion.R).Int("g", _fusion.G).Int("b", _fusion.B)
                    .Int("brightness", _fusion.Brightness).Bool("rainbow", _fusion.Rainbow).EndObject();
            }
            else if (_msi != null && _msi.Supported)
            {
                j.BeginObject("rgb").Bool("supported", true).Str("kind", "msi-mystic-light")
                    .Str("product", _msi.Product)
                    .Int("maxBrightness", MysticLight.BrightnessMax)
                    .Int("r", _msi.R).Int("g", _msi.G).Int("b", _msi.B)
                    .Int("brightness", _msi.Brightness).Bool("rainbow", _msi.Rainbow).EndObject();
            }
            else j.Null("rgb");
            if (_ec != null && _ec.Readable) j.Bool("fanBoost", _ec.BoostOn); else j.Null("fanBoost");
            _pm?.Update();
            if (_intel != null)
            {
                _intel.OemPl1W = _ec != null && _ec.Readable ? _ec.TdpPl1W : null;
                _intel.OemPl2W = _ec != null && _ec.Readable ? _ec.TdpPl2W : null;
                _intel.Update(cpuLoad);
            }
            if (_pm != null && _pm.HasValues)
            {
                j.BeginObject("cpuLimits").Str("vendor", "amd").Str("tableVersion", "0x" + _pm.TableVersion.ToString("X8"));
                Limit(j, "ppt", _pm.Ppt);
                Limit(j, "tdc", _pm.Tdc);
                Limit(j, "edc", _pm.Edc);
                Limit(j, "thm", _pm.Thm);
                j.EndObject();
            }
            else if (_intel != null && _intel.HasValues)
            {
                var l = _intel.Limits;
                j.BeginObject("cpuLimits").Str("vendor", "intel");
                j.BeginObject("pl1").Num("limit", l.Pl1W).Num("value", _intel.PackageW).EndObject();
                j.BeginObject("pl2").Num("limit", l.Pl2W).Num("value", _intel.PackageW).EndObject();
                j.BeginObject("thm").Num("limit", _intel.TjMax).Num("value", _intel.TempC).EndObject();
                j.Num("pl1WindowS", l.Pl1WindowS).Bool("pl1Enabled", l.Pl1Enabled).Bool("pl2Enabled", l.Pl2Enabled).Bool("locked", l.Locked);
                LimitCopy(j, "msr", _intel.MsrLimits);
                LimitCopy(j, "mmio", _intel.MmioLimits);
                j.Num("observedCapW", _intel.ObservedCapW);
                if (_ec != null && _ec.Readable && (_ec.TdpPl1W != null || _ec.TdpPl2W != null))
                    j.BeginObject("ec").Num("pl1", _ec.TdpPl1W).Num("pl2", _ec.TdpPl2W).Num("pl4", _ec.TdpPl4W).EndObject();
                else j.Null("ec");
                j.BeginArray("reasons");
                foreach (string r in _intel.Reasons) j.RawString(r);
                j.EndArray();
                j.EndObject();
            }
            else j.Null("cpuLimits");
            j.BeginArray("netApps");
            if (_net != null)
            {
                foreach (NetTracker.Entry e in _net.Poll())
                {
                    j.BeginObject().Int("pid", e.Pid).Str("name", e.Name).Str("path", e.Path)
                        .Num("rxBps", e.RxBps).Num("txBps", e.TxBps).Int("rxTotal", e.RxTotal).Int("txTotal", e.TxTotal)
                        .Int("connections", e.Connections).Str("remote", e.Remote).Str("remoteHost", e.RemoteHost).Int("remotePort", e.RemotePort).Str("proto", e.Proto)
                        .Int("connsTotal", e.ConnsTotal).BeginArray("conns");
                    foreach (NetTracker.Conn c in e.Conns)
                        j.BeginObject().Str("addr", c.Addr).Str("host", c.Host).Int("port", c.Port).Str("proto", c.Proto).Bool("public", c.Public)
                            .Num("rxBps", c.RxBps).Num("txBps", c.TxBps).Int("rxTotal", c.RxTotal).Int("txTotal", c.TxTotal).EndObject();
                    j.EndArray().EndObject();
                }
            }
            j.EndArray();
            j.Bool("netAvailable", _net != null && _net.Available);
            j.Str("netError", _net?.Error);
            if (_rules != null)
                j.BeginObject("netRules").Bool("busy", _rules.Busy).Int("applied", _rules.Applied).Str("error", _rules.Error).EndObject();
            else j.Null("netRules");
            j.Bool("fpsAvailable", _fps != null && _fps.Available);
            j.Str("ecBackend", _ec != null && _ec.Detected ? "uniwill" : _clevo != null && _clevo.Detected ? "clevo" : null);
            j.Bool("ecEnabled", (_ec != null && _ec.Enabled) || (_clevo != null && _clevo.Enabled));
            j.Bool("elevated", _elevated);
            bool ecReads = (_ec != null && _ec.Readable) || (_clevo != null && _clevo.Readable);
            string driverHint = _elevated && cpuTempSensors && !cpuTempValues && !ecReads
                ? "CPU çekirdek sıcaklıkları ve anakart fanları için PawnIO sürücüsü gerekli (pawnio.eu)"
                : null;
            string busy = _ec != null && _ec.Busy ? "Fan tablosu hazırlanıyor (ilk seferde yaklaşık 20 sn sürer)…" : null;
            j.Str("message", _lhmError ?? busy ?? _ec?.Message ?? _clevo?.Message ?? driverHint
                ?? (_elevated ? null : "Yönetici izni olmadan sınırlı sensör verisi"));
            j.EndObject();
            return j.ToString();
        }

        private static void LimitCopy(Json j, string key, IntelPowerLimits.Decoded? d)
        {
            if (d == null) { j.Null(key); return; }
            j.BeginObject(key).Num("pl1", d.Value.Pl1W).Num("pl2", d.Value.Pl2W).Bool("pl1Enabled", d.Value.Pl1Enabled)
                .Bool("pl2Enabled", d.Value.Pl2Enabled).EndObject();
        }

        private static void Limit(Json j, string key, AmdPmTable.Pair p)
        {
            j.BeginObject(key).Num("limit", p.Limit).Num("value", p.Value).EndObject();
        }

        private static void EcSensor(Json j, string id, string hw, string name, string kind, float? value)
        {
            j.BeginObject().Str("id", id).Str("hardware", hw).Str("hardwareType", "EmbeddedController")
                .Str("name", name).Str("kind", kind).Num("value", value).Num("min", null).Num("max", null).EndObject();
        }
    }
}
