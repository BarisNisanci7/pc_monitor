using System;
using System.Management;
using System.Threading;

namespace PcmBridge
{
    /// <summary>
    /// Embedded-controller access for Uniwill / Tongfang chassis laptops (sold as Monster,
    /// XMG, TUXEDO, Eluktronics, ...) through the vendor ACPI-WMI method
    /// AcpiTest_MULong.GetSetULong — the interface the OEM control center itself uses.
    /// Register map and sequences follow the Linux uniwill-laptop / tuxedo-drivers sources
    /// and were verified on a Monster Tulpar T7 V20.5.
    ///
    /// One EC transaction takes ~140 ms in firmware, whatever API issues it. Everything is
    /// therefore built around issuing as few as possible: a single worker thread owns the EC,
    /// reads one sensor per step, and applies fan / lighting requests in the background with
    /// "latest request wins", so callers never block on the EC.
    /// </summary>
    internal sealed class UniwillEc
    {
        private const ushort CpuTemp = 0x043E, GpuTemp = 0x044F;
        private const ushort Fan1RpmHi = 0x0464, Fan2RpmHi = 0x046C;   // big-endian pairs
        private const ushort Pwm1 = 0x075B;                             // Pwm2 follows at 0x075C
        private const ushort Pwm1Write = 0x1804, Pwm2Write = 0x1809;
        private const ushort ApOem = 0x0741, FanMode = 0x0751, Caps = 0x078E;
        private const ushort SplitTables = 0x07C5, EnableTables = 0x07C6;
        private const ushort CpuEnd = 0x0F00, CpuSpeed = 0x0F20, GpuEnd = 0x0F30, GpuSpeed = 0x0F50;
        private const ushort Features1 = 0x0766, KbStatus = 0x078C, KbMode = 0x0767;
        private const ushort KbRed = 0x0769, KbGreen = 0x076A, KbBlue = 0x076B;
        private const int KbChannelMax = 50;
        // CPU power limits kept by the EC (W, one byte each): PL1, PL2, PL4 at 0x0783..0x0785, as in
        // tuxedo-drivers tuxedo_io.c (uw_get_tdp). 0x0727 bit 7 = PL4 is stored halved.
        private const ushort TdpBase = 0x0783, CustomProfile = 0x0727;
        public const int KbBrightnessMax = 4;
        private const int PwmMax = 200;
        /// <summary>Manual duty never goes below this: a crashed helper must not leave fans stopped.</summary>
        public const int MinPercent = 30;
        private const int FailsafeTempC = 92;
        private const int SensorStepMs = 350;

        private readonly object _lock = new object();   // guards the request fields below
        private ManagementObject _obj;
        private Thread _worker;
        private volatile bool _stop;
        private readonly AutoResetEvent _wake = new AutoResetEvent(false);

        // ---- requests (set by callers, consumed by the worker; latest wins) ----
        private float? _reqFan0, _reqFan1;
        private bool _reqAuto, _reqBoostOff, _reqLayout;
        private int[] _reqRgb;   // r, g, b, brightness, rainbow

        // ---- EC-side state (worker only) ----
        private bool _layoutReady;     // our single-zone layout is in the tables
        private bool _active;          // table switches are set by us
        private byte? _savedApOem;
        private byte[] _savedTables;   // OEM table, only when its custom mode was live
        private byte _savedSplit, _savedEnable;
        private int _duty0 = -1, _duty1 = -1;
        private int _kbCr = -1, _kbCg = -1, _kbCb = -1, _kbLevel = -1, _kbModeBits = -1, _kbStatusLow = -1;
        private bool _kbRainbowWritten;
        private int _sensorStep, _probeCountdown;

        public bool Detected { get; private set; }
        public bool Readable { get; private set; }
        public bool WriteCapable { get; private set; }
        public bool Enabled { get; private set; }
        public bool RgbSupported { get; private set; }
        /// <summary>True while a long EC job (first-time table set-up, restore) is running.</summary>
        public volatile bool Busy;
        public volatile string Message;

        public float? CpuTempC, GpuTempC, Fan1Rpm, Fan2Rpm, Fan1Pct, Fan2Pct;
        public volatile bool Fan1Manual, Fan2Manual;
        /// <summary>EC "full fan" boost (Fn fan key / OEM turbo): both fans pinned at maximum.</summary>
        public volatile bool BoostOn;
        public int KbR, KbG, KbB, KbBrightness;
        /// <summary>CPU power limits held by the EC (OEM power mode), W; null when not readable.</summary>
        public int? TdpPl1W, TdpPl2W, TdpPl4W;
        private int _tdpCountdown;
        public bool KbRainbow;

        public UniwillEc(bool elevated)
        {
            try
            {
                using (var searcher = new ManagementObjectSearcher(@"root\WMI", "SELECT * FROM AcpiTest_MULong"))
                {
                    foreach (ManagementObject o in searcher.Get()) { _obj = o; break; }
                }
                // The class alone is not proof (it is a generic ACPI test MOF name):
                // the GetSetULong method plus plausible readings are.
                Detected = _obj != null && HasMethod("GetSetULong");
            }
            catch
            {
                Detected = false;
            }
            if (!Detected) return;
            if (!elevated)
            {
                Message = "Dizüstü EC sensörleri yönetici izni gerektirir";
                return;
            }
            Probe();
            if (Detected)
            {
                _worker = new Thread(WorkerLoop) { IsBackground = true, Name = "ec" };
                _worker.Start();
            }
        }

        private bool HasMethod(string name)
        {
            try
            {
                using (var cls = new ManagementClass(@"root\WMI", "AcpiTest_MULong", null))
                {
                    foreach (MethodData m in cls.Methods) if (m.Name == name) return true;
                }
            }
            catch { }
            return false;
        }

        // ------------------------------------------------------------------ raw access

        private uint Call(ulong data)
        {
            using (ManagementBaseObject args = _obj.GetMethodParameters("GetSetULong"))
            {
                args["Data"] = data;
                using (ManagementBaseObject result = _obj.InvokeMethod("GetSetULong", args, null))
                {
                    return Convert.ToUInt32(result["Return"]);
                }
            }
        }

        /// <summary>Reads a register; the reply also carries the following register in its second byte.</summary>
        private uint ReadRaw(ushort addr)
        {
            // 0xFEFEFEFE = the EC was busy (the OEM service talks to it too): try again.
            for (int attempt = 0; ; attempt++)
            {
                uint ret = Call(addr | (1UL << 40));
                if (ret != 0xFEFEFEFE) return ret;
                if (attempt >= 3) throw new InvalidOperationException("EC iletişim hatası (0x" + addr.ToString("x4") + ")");
                Thread.Sleep(25);
            }
        }

        private byte Read(ushort addr) => (byte)(ReadRaw(addr) & 0xFF);

        private void WriteRaw(ushort addr, byte value) => Call(addr | ((ulong)value << 16));

        /// <summary>Write verified by read-back, for the registers that decide who controls the fans.</summary>
        private void Write(ushort addr, byte value)
        {
            for (int attempt = 0; attempt < 3; attempt++)
            {
                WriteRaw(addr, value);
                if (Read(addr) == value) return;
                Thread.Sleep(50);
            }
            throw new InvalidOperationException("EC yazma doğrulanamadı (0x" + addr.ToString("x4") + ")");
        }

        // ------------------------------------------------------------------ detection

        /// <summary>Checks that the EC answers with a plausible Uniwill layout and reads its capabilities.</summary>
        private void Probe()
        {
            try
            {
                int cpu = Read(CpuTemp);
                int rpm = (int)Rpm(ReadRaw(Fan1RpmHi));
                if (cpu < 10 || cpu > 115 || rpm > 12000)
                {
                    Detected = false; // not a Uniwill EC layout
                    return;
                }
                CpuTempC = cpu;
                Fan1Rpm = rpm;
                WriteCapable = (Read(Caps) & 0x40) != 0;
                // Power limits right away: the first fan-table set-up can keep the worker busy for
                // ~20 s, and until then the Intel card would show only the (higher) MSR limits.
                try { ReadTdp(); _tdpCountdown = 6; } catch { }
                try
                {
                    RgbSupported = (Read(Features1) & 0x04) != 0;
                    if (RgbSupported)
                    {
                        uint c = ReadRaw(KbRed);   // red and green in one reply
                        KbR = Math.Min(255, (int)(c & 0xFF) * 255 / KbChannelMax);
                        KbG = Math.Min(255, (int)((c >> 8) & 0xFF) * 255 / KbChannelMax);
                        KbB = Math.Min(255, Read(KbBlue) * 255 / KbChannelMax);
                        KbBrightness = Math.Min(KbBrightnessMax, Read(KbStatus) >> 5);
                        KbRainbow = (Read(KbMode) & 0x80) != 0;
                    }
                }
                catch { RgbSupported = false; }
                Readable = true;
                Message = WriteCapable ? null : "Bu EC özel fan tablosunu desteklemiyor: yalnızca izleme";
            }
            catch (Exception ex)
            {
                Readable = false;
                Message = "EC okunamadı: " + ex.Message;
            }
        }

        // ------------------------------------------------------------------ public requests (never block on the EC)

        public void SetEnabled(bool on)
        {
            lock (_lock)
            {
                if (on && !(Readable && WriteCapable))
                    throw new InvalidOperationException(Message ?? "Bu makinede EC fan kontrolü desteklenmiyor");
                Enabled = on;
                if (on) _reqLayout = true;          // lay the tables out ahead of the first use
                else { _reqAuto = true; _reqFan0 = _reqFan1 = null; Fan1Manual = Fan2Manual = false; }
            }
            _wake.Set();
        }

        public void SetFan(int fan, float percent)
        {
            lock (_lock)
            {
                if (!Enabled) throw new InvalidOperationException("EC fan kontrolü etkin değil");
                if ((CpuTempC ?? 0) >= FailsafeTempC) throw new InvalidOperationException("Sıcaklık çok yüksek: manuel fan reddedildi");
                float p = Math.Max(MinPercent, Math.Min(100, percent));
                if (fan == 0) { _reqFan0 = p; Fan1Manual = true; Fan1Pct = p; }
                else { _reqFan1 = p; Fan2Manual = true; Fan2Pct = p; }
                _reqAuto = false;
            }
            _wake.Set();
        }

        /// <summary>The EC tables are global: handing one fan back hands both back.</summary>
        public void SetAuto()
        {
            lock (_lock)
            {
                _reqAuto = true;
                _reqFan0 = _reqFan1 = null;
                Fan1Manual = Fan2Manual = false;
            }
            _wake.Set();
        }

        public void BoostOff()
        {
            if (!Readable) throw new InvalidOperationException("EC okunamıyor");
            lock (_lock) { _reqBoostOff = true; }
            BoostOn = false;
            _wake.Set();
        }

        public void SetRgb(int r, int g, int b, int brightness, bool rainbow)
        {
            if (!RgbSupported) throw new InvalidOperationException("Bu makinede EC klavye aydınlatması bulunamadı");
            brightness = Math.Max(0, Math.Min(KbBrightnessMax, brightness));
            lock (_lock) { _reqRgb = new[] { r, g, b, brightness, rainbow ? 1 : 0 }; }
            KbR = r; KbG = g; KbB = b; KbBrightness = brightness; KbRainbow = rainbow;
            _wake.Set();
        }

        /// <summary>Kept for the poll path: readings are refreshed by the worker, nothing to do here.</summary>
        public void Update() { }

        // ------------------------------------------------------------------ worker

        private void WorkerLoop()
        {
            while (!_stop)
            {
                bool worked = false;
                try
                {
                    if (!Readable)
                    {
                        // A failed first contact is not final.
                        if (--_probeCountdown <= 0) { _probeCountdown = 10; Probe(); }
                    }
                    else
                    {
                        worked = RunRequests();
                        if (!worked) SensorStep();
                    }
                }
                catch (Exception ex)
                {
                    Message = "EC hatası: " + ex.Message;
                }
                // Straight on to the next request after one was served; otherwise pace the sensor reads.
                if (!worked) _wake.WaitOne(SensorStepMs);
            }
        }

        /// <summary>Executes the pending requests; returns false when there was nothing to do.</summary>
        private bool RunRequests()
        {
            bool auto, boostOff, layout;
            float? f0, f1;
            int[] rgb;
            lock (_lock)
            {
                auto = _reqAuto; boostOff = _reqBoostOff; layout = _reqLayout;
                f0 = _reqFan0; f1 = _reqFan1; rgb = _reqRgb;
                _reqAuto = _reqBoostOff = _reqLayout = false;
                _reqFan0 = _reqFan1 = null; _reqRgb = null;
            }
            if (!auto && !boostOff && !layout && f0 == null && f1 == null && rgb == null) return false;

            if (rgb != null) ApplyRgb(rgb);
            if (boostOff)
            {
                byte mode = Read(FanMode);
                if ((mode & 0x40) != 0) Write(FanMode, (byte)(mode & ~0x40));
            }
            if (auto) Release();
            if (layout && !_active && !_layoutReady) AdoptLayout();
            if (layout && !_active && !_layoutReady && (Read(EnableTables) & 0x04) == 0)
            {
                // Tables are not in use by the firmware right now: prepare them so the first
                // real request only has to flip the switches.
                Busy = true;
                try { WriteLayout(ToDuty(MinPercent), ToDuty(MinPercent)); }
                finally { Busy = false; }
            }
            if ((f0 != null || f1 != null) && Enabled)
            {
                Activate(f0, f1);
                if (f0 != null) SetDuty(0, ToDuty(f0.Value));
                if (f1 != null) SetDuty(1, ToDuty(f1.Value));
                Message = null;
            }
            return true;
        }

        private void SensorStep()
        {
            switch (_sensorStep++ % 9)
            {
                case 0: case 4: CpuTempC = Read(CpuTemp); break;
                case 1: case 5: { int g = Read(GpuTemp); GpuTempC = g > 0 ? g : (float?)null; break; }
                case 2: case 6: Fan1Rpm = Rpm(ReadRaw(Fan1RpmHi)); break;
                case 3: case 7: Fan2Rpm = Rpm(ReadRaw(Fan2RpmHi)); break;
                default:
                {
                    uint p = ReadRaw(Pwm1);
                    if (!_active)
                    {
                        Fan1Pct = (p & 0xFF) * 100f / PwmMax;
                        Fan2Pct = ((p >> 8) & 0xFF) * 100f / PwmMax;
                    }
                    BoostOn = (Read(FanMode) & 0x40) != 0;
                    if (--_tdpCountdown <= 0) { _tdpCountdown = 6; ReadTdp(); } // ~every 20 s
                    break;
                }
            }
            // Failsafe: manual duty is never allowed to cook the machine.
            if (_active && ((CpuTempC ?? 0) >= FailsafeTempC || (GpuTempC ?? 0) >= FailsafeTempC))
            {
                lock (_lock) { _reqFan0 = _reqFan1 = null; Fan1Manual = Fan2Manual = false; }
                Release();
                Message = "Sıcaklık " + FailsafeTempC + "°C üstüne çıktı: fanlar otomatiğe alındı";
            }
        }

        private void ReadTdp()
        {
            uint a = ReadRaw(TdpBase);              // PL1 | PL2 << 8
            uint b = ReadRaw((ushort)(TdpBase + 2)); // PL4
            int pl1 = (int)(a & 0xFF), pl2 = (int)((a >> 8) & 0xFF), pl4 = (int)(b & 0xFF);
            if (pl1 == 0 && pl2 == 0) { TdpPl1W = TdpPl2W = TdpPl4W = null; return; }
            if (pl4 > 0 && (Read(CustomProfile) & 0x80) != 0) pl4 *= 2;
            TdpPl1W = pl1 > 0 ? pl1 : (int?)null;
            TdpPl2W = pl2 > 0 ? pl2 : (int?)null;
            TdpPl4W = pl4 > 0 ? pl4 : (int?)null;
        }

        private static float Rpm(uint raw) => ((raw & 0xFF) << 8) | ((raw >> 8) & 0xFF);

        private static byte ToDuty(float percent)
        {
            int p = (int)Math.Round(Math.Max(MinPercent, Math.Min(100, percent)));
            return (byte)(p * PwmMax / 100);
        }

        // ------------------------------------------------------------------ fan tables

        /// <summary>
        /// One flat zone per fan: zone 0 spans 0..115 °C (CPU) / 0..120 °C (GPU) at the requested
        /// duty, zones 1..15 are unreachable dummies at full speed, so anything hotter still gets
        /// maximum cooling. 96 writes, checked afterwards with 48 two-register reads.
        /// </summary>
        private void WriteLayout(byte d0, byte d1)
        {
            var want = new byte[0x60];
            for (int i = 0; i < 16; i++)
            {
                want[0x00 + i] = (byte)(i == 0 ? 115 : 115 + i + 1);
                want[0x10 + i] = (byte)(i == 0 ? 0 : 115 + i);
                want[0x20 + i] = i == 0 ? d0 : (byte)PwmMax;
                want[0x30 + i] = (byte)(i == 0 ? 120 : 120 + i + 1);
                want[0x40 + i] = (byte)(i == 0 ? 0 : 120 + i);
                want[0x50 + i] = i == 0 ? d1 : (byte)PwmMax;
            }
            WriteBlock(want);
            _duty0 = d0; _duty1 = d1;
            _layoutReady = true;
        }

        /// <summary>Writes the 0x0F00..0x0F5F block, then verifies it with two-register reads.</summary>
        private void WriteBlock(byte[] want)
        {
            for (int i = 0; i < want.Length; i++) WriteRaw((ushort)(CpuEnd + i), want[i]);
            for (int i = 0; i < want.Length; i += 2)
            {
                uint r = ReadRaw((ushort)(CpuEnd + i));
                if ((r & 0xFF) != want[i]) Write((ushort)(CpuEnd + i), want[i]);
                if (((r >> 8) & 0xFF) != want[i + 1]) Write((ushort)(CpuEnd + i + 1), want[i + 1]);
            }
        }

        /// <summary>Cheap check (2 reads) that nobody rewrote the tables since we laid them out.</summary>
        private bool LayoutIntact()
        {
            uint c = ReadRaw((ushort)(CpuEnd + 1)), g = ReadRaw((ushort)(GpuEnd + 1));
            return (c & 0xFFFF) == (117 | (118 << 8)) && (g & 0xFFFF) == (122 | (123 << 8));
        }

        /// <summary>
        /// The EC keeps the tables across helper restarts: if our layout is still there (checked
        /// with 7 two-register reads instead of rewriting 96 bytes, ~20 s), take it over as is.
        /// Zone-0 duties are unknown, so the first SetDuty writes them.
        /// </summary>
        private void AdoptLayout()
        {
            bool Pair(int off, int lo, int hi) => (ReadRaw((ushort)(CpuEnd + off)) & 0xFFFF) == (uint)(lo | (hi << 8));
            if (Pair(0x00, 115, 117) && Pair(0x01, 117, 118) && Pair(0x10, 0, 116) && Pair(0x21, PwmMax, PwmMax)
                && Pair(0x30, 120, 122) && Pair(0x40, 0, 121) && Pair(0x51, PwmMax, PwmMax))
            {
                _layoutReady = true;
                _duty0 = _duty1 = -1;
            }
        }

        private void Activate(float? f0, float? f1)
        {
            if (_active) return;
            byte enable = Read(EnableTables);
            byte split = Read(SplitTables);
            bool oemLive = (enable & 0x04) != 0;

            if (!_layoutReady) AdoptLayout();
            if (!_layoutReady || !LayoutIntact())
            {
                Busy = true;
                try
                {
                    if (oemLive)
                    {
                        // The OEM tool's own custom curve is live: keep a copy to put back, and
                        // let the firmware curve run while the tables are rewritten.
                        var saved = new byte[0x60];
                        for (int i = 0; i < saved.Length; i += 2)
                        {
                            uint r = ReadRaw((ushort)(CpuEnd + i));
                            saved[i] = (byte)(r & 0xFF); saved[i + 1] = (byte)((r >> 8) & 0xFF);
                        }
                        _savedTables = saved; _savedSplit = split; _savedEnable = enable;
                        Write(EnableTables, (byte)(enable & ~0x04));
                    }
                    uint pwm = ReadRaw(Pwm1);
                    int floor = MinPercent * PwmMax / 100;
                    byte d0 = f0 != null ? ToDuty(f0.Value) : (byte)Math.Min(PwmMax, Math.Max((int)(pwm & 0xFF), floor));
                    byte d1 = f1 != null ? ToDuty(f1.Value) : (byte)Math.Min(PwmMax, Math.Max((int)((pwm >> 8) & 0xFF), floor));
                    WriteLayout(d0, d1);
                }
                finally { Busy = false; }
            }

            byte mode = Read(FanMode);
            if ((mode & 0x40) != 0) Write(FanMode, (byte)(mode & ~0x40)); // leave full-fan boost
            byte ap = Read(ApOem);
            _savedApOem = ap;
            if ((ap & 0x01) == 0) Write(ApOem, (byte)(ap | 0x01));        // manual control enable
            Write(SplitTables, (byte)(Read(SplitTables) | 0x80));
            Write(EnableTables, (byte)(Read(EnableTables) | 0x04));
            _active = true;
        }

        private void SetDuty(int fan, byte duty)
        {
            if ((fan == 0 ? _duty0 : _duty1) != duty)
            {
                Write(fan == 0 ? CpuSpeed : GpuSpeed, duty);      // the table entry the EC follows
                if (fan == 0) _duty0 = duty; else _duty1 = duty;
            }
            WriteRaw(fan == 0 ? Pwm1Write : Pwm2Write, duty);     // and the live duty, for an instant reaction
        }

        /// <summary>Hands the fans back to the firmware (or to the OEM curve that was live before).</summary>
        private void Release()
        {
            if (!_active) return;
            try
            {
                if (_savedTables != null)
                {
                    Busy = true;
                    Write(EnableTables, (byte)(Read(EnableTables) & ~0x04));
                    WriteBlock(_savedTables);
                    Write(SplitTables, _savedSplit);
                    Write(EnableTables, _savedEnable);
                    _savedTables = null;
                    _layoutReady = false;
                }
                else
                {
                    Write(EnableTables, (byte)(Read(EnableTables) & ~0x04));
                    Write(SplitTables, (byte)(Read(SplitTables) & ~0x80));
                }
                if (_savedApOem.HasValue && (_savedApOem.Value & 0x01) == 0)
                    Write(ApOem, (byte)(Read(ApOem) & ~0x01));
                _active = false;
            }
            catch (Exception ex)
            {
                Message = "Fanlar otomatiğe alınamadı: " + ex.Message;
            }
            finally { Busy = false; }
        }

        // ------------------------------------------------------------------ keyboard lighting

        private void ApplyRgb(int[] q)
        {
            int r = q[0], g = q[1], b = q[2], brightness = q[3];
            bool rainbow = q[4] != 0;
            int cr = Math.Max(0, Math.Min(255, r)) * KbChannelMax / 255;
            int cg = Math.Max(0, Math.Min(255, g)) * KbChannelMax / 255;
            int cb = Math.Max(0, Math.Min(255, b)) * KbChannelMax / 255;
            // All-zero makes the EC fall back to its factory colour: black is done with brightness.
            if (cr == 0 && cg == 0 && cb == 0)
            {
                if (r == 0 && g == 0 && b == 0) brightness = 0;
                if (r >= g && r >= b) cr = 1; else if (g >= b) cg = 1; else cb = 1;
            }
            if (_kbModeBits < 0) { int m = Read(KbMode); _kbModeBits = m & ~0xA0; _kbRainbowWritten = (m & 0x80) != 0; }
            if (_kbStatusLow < 0) _kbStatusLow = Read(KbStatus) & 0x0f;   // bits the EC wants preserved
            bool colour = cr != _kbCr || cg != _kbCg || cb != _kbCb || rainbow != _kbRainbowWritten;
            if (cr != _kbCr) { WriteRaw(KbRed, (byte)cr); _kbCr = cr; }
            if (cg != _kbCg) { WriteRaw(KbGreen, (byte)cg); _kbCg = cg; }
            if (cb != _kbCb) { WriteRaw(KbBlue, (byte)cb); _kbCb = cb; }
            if (colour)
            {
                WriteRaw(KbMode, (byte)(_kbModeBits | (rainbow ? 0x80 : 0) | 0x20));   // apply colour
                _kbRainbowWritten = rainbow;
            }
            if (brightness != _kbLevel)
            {
                WriteRaw(KbStatus, (byte)(_kbStatusLow | (brightness << 5) | 0x10));   // set level, apply
                _kbLevel = brightness;
            }
        }

        // ------------------------------------------------------------------ shutdown

        public void Close()
        {
            _stop = true;
            _wake.Set();
            try { _worker?.Join(60000); } catch { }
            // The worker has stopped: finish on this thread so fans are never left pinned.
            try { if (Readable) Release(); } catch { }
            Fan1Manual = Fan2Manual = false;
            try { _obj?.Dispose(); } catch { }
        }
    }
}
