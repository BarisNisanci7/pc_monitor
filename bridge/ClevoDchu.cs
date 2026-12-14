using System;
using System.IO;
using System.Runtime.InteropServices;

namespace PcmBridge
{
    /// <summary>
    /// Fan and keyboard-light access for Clevo chassis laptops (sold as Monster Abra, XMG, Schenker,
    /// Sager, System76, ...) through the OEM "DCHU" interface: InsydeDCHU.dll from the Clevo ACPI
    /// driver package (DriverStore\acpi0002.inf_*), the same library the OEM Control Center calls.
    /// The library is not shipped with PC Monitor; it is used only when the OEM driver is installed.
    ///
    /// Command numbers match the Linux tuxedo-drivers clevo_interfaces.h (the firmware defines them,
    /// not the model): 0x63/0x64 fan info, 0x68 fan duty, 0x69 fan auto, 0x67 keyboard LED.
    /// Verified on a Monster Abra A7 V12.2.
    /// </summary>
    internal sealed class ClevoDchu
    {
        private const int CmdFan1Info = 0x63, CmdFan2Info = 0x64;
        private const int CmdKbLed = 0x67, CmdFanDuty = 0x68, CmdFanAuto = 0x69;
        private const uint KbBrightnessCmd = 0xF4000000, KbCustom = 0x10000000, KbCycle = 0x33010000;
        private static readonly uint[] KbZones = { 0xF0000000, 0xF1000000, 0xF2000000 };
        /// <summary>OEM app levels 1..4 (0 = off), as raw firmware values.</summary>
        private static readonly int[] KbLevels = { 0, 47, 95, 143, 191 };
        public const int KbBrightnessMax = 4;
        /// <summary>Manual duty never goes below this: a crashed helper must not leave fans stopped.</summary>
        public const int MinPercent = 30;
        private const int FailsafeTempC = 92;

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern IntPtr LoadLibraryExW(string path, IntPtr file, uint flags);
        private const uint LoadWithAlteredSearchPath = 0x8;   // dependencies from the DLL's own folder

        // Resolved against the module LoadLibraryW loaded from the driver folder.
        [DllImport("InsydeDCHU.dll", EntryPoint = "SetDCHU_Data")]
        private static extern int SetDchuData(int command, byte[] buffer, int length);

        [DllImport("InsydeDCHU.dll", EntryPoint = "GetDCHU_Data_Integer")]
        private static extern int GetDchuInt(int command, ref int data);

        private readonly object _lock = new object();
        private int _duty0 = -1, _duty1 = -1;   // manual duty 0..255, -1 = firmware auto
        private int _tick, _hot;
        private const int FailsafeReadings = 3;

        public bool Detected { get; private set; }
        public bool Readable { get; private set; }
        public bool Enabled { get; private set; }
        public bool RgbSupported { get; private set; }
        public string Message;

        public float? CpuTempC, GpuTempC, Fan1Pct, Fan2Pct;
        public bool Fan1Manual => _duty0 >= 0;
        public bool Fan2Manual => _duty1 >= 0;
        public int KbR = 255, KbG = 255, KbB = 255, KbBrightness = KbBrightnessMax;
        public bool KbRainbow;

        public ClevoDchu()
        {
            try
            {
                string dll = FindLibrary();
                if (dll == null || LoadLibraryExW(dll, IntPtr.Zero, LoadWithAlteredSearchPath) == IntPtr.Zero) return;
                int info = 0;
                GetDchuInt(CmdFan1Info, ref info);
                if (info == 0) return;   // library present but no Clevo firmware behind it
                Detected = Readable = true;
                RgbSupported = true;
                Update();
            }
            catch (Exception ex)
            {
                Detected = Readable = RgbSupported = false;
                Message = "Clevo arayüzü açılamadı: " + ex.Message;
            }
        }

        /// <summary>InsydeDCHU.dll of the installed Clevo ACPI driver, newest first; Control Center's copy as fallback.</summary>
        private static string FindLibrary()
        {
            try
            {
                string repo = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System), "DriverStore", "FileRepository");
                string best = null;
                DateTime bestTime = DateTime.MinValue;
                foreach (string dir in Directory.GetDirectories(repo, "acpi0002.inf_amd64_*"))
                {
                    string f = Path.Combine(dir, "InsydeDCHU.dll");
                    if (!File.Exists(f)) continue;
                    DateTime t = File.GetLastWriteTimeUtc(f);
                    if (t > bestTime) { best = f; bestTime = t; }
                }
                if (best != null) return best;
            }
            catch { }
            string cc = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86), "ControlCenter", "InsydeDCHU.dll");
            return File.Exists(cc) ? cc : null;
        }

        private static void Send(int command, uint value)
        {
            SetDchuData(command, BitConverter.GetBytes(value), 4);
        }

        public void SetEnabled(bool on)
        {
            lock (_lock)
            {
                if (!Detected) return;
                if (!on && Enabled) RestoreAuto();
                Enabled = on;
            }
        }

        /// <summary>Firmware sets both fans in one call: byte 0 = fan 1, byte 1 = fan 2 (0..255).</summary>
        public void SetFan(int fan, float percent)
        {
            lock (_lock)
            {
                if (!Enabled) throw new InvalidOperationException("Dizüstü fan kontrolü kapalı (Ayarlar)");
                int duty = (int)Math.Round(Math.Max(MinPercent, Math.Min(100f, percent)) * 255f / 100f);
                if (fan == 0) _duty0 = duty; else _duty1 = duty;
                Message = null;
                ApplyDuty();
            }
        }

        public void SetAuto()
        {
            lock (_lock) { if (Detected) RestoreAuto(); }
        }

        private void RestoreAuto()
        {
            _duty0 = _duty1 = -1;
            Send(CmdFanAuto, 0xF);
        }

        /// <summary>A fan left on auto keeps its current firmware duty, so the other one can be set alone.</summary>
        private void ApplyDuty()
        {
            int d0 = _duty0 >= 0 ? _duty0 : PctToDuty(Fan1Pct);
            int d1 = _duty1 >= 0 ? _duty1 : PctToDuty(Fan2Pct);
            Send(CmdFanDuty, (uint)(d0 & 0xFF) | (uint)((d1 & 0xFF) << 8));
        }

        private static int PctToDuty(float? pct) => pct.HasValue ? (int)Math.Round(pct.Value * 255f / 100f) : 255;

        public void SetRgb(int r, int g, int b, int brightness, bool rainbow)
        {
            lock (_lock)
            {
                if (!RgbSupported) return;
                r = Clamp(r); g = Clamp(g); b = Clamp(b);
                brightness = Math.Max(0, Math.Min(KbBrightnessMax, brightness));
                if (rainbow) Send(CmdKbLed, KbCycle);
                else
                {
                    Send(CmdKbLed, KbCustom);
                    uint color = (uint)((b << 16) | (r << 8) | g);
                    foreach (uint zone in KbZones) Send(CmdKbLed, zone | color);
                }
                Send(CmdKbLed, KbBrightnessCmd | (uint)KbLevels[brightness]);
                KbR = r; KbG = g; KbB = b; KbBrightness = brightness; KbRainbow = rainbow;
            }
        }

        private static int Clamp(int v) => Math.Max(0, Math.Min(255, v));

        /// <summary>
        /// Fan info word: byte 0 = duty (0..255), byte 2 = the temperature that fan follows.
        /// Manual duty is written again every few seconds (the firmware may take it back) and
        /// dropped for firmware auto when a fan's temperature reaches the failsafe.
        /// </summary>
        public void Update()
        {
            lock (_lock)
            {
                if (!Readable) return;
                int f1 = 0, f2 = 0;
                try
                {
                    GetDchuInt(CmdFan1Info, ref f1);
                    GetDchuInt(CmdFan2Info, ref f2);
                }
                catch { return; }
                Fan1Pct = (float)Math.Round((f1 & 0xFF) * 100f / 255f);
                Fan2Pct = (float)Math.Round((f2 & 0xFF) * 100f / 255f);
                CpuTempC = Temp(f1);
                GpuTempC = Temp(f2);

                if (_duty0 < 0 && _duty1 < 0) { _hot = 0; return; }
                // Laptop CPUs touch the limit for a moment under bursts: act on a sustained reading only.
                bool hot = (CpuTempC ?? 0) >= FailsafeTempC || (GpuTempC ?? 0) >= FailsafeTempC;
                _hot = hot ? _hot + 1 : 0;
                if (_hot >= FailsafeReadings)
                {
                    _hot = 0;
                    RestoreAuto();
                    Message = "Sıcaklık " + FailsafeTempC + " °C'ye ulaştı; fanlar otomatiğe alındı.";
                    return;
                }
                if (++_tick % 3 == 0) ApplyDuty();
            }
        }

        private static float? Temp(int info)
        {
            int t = (info >> 16) & 0xFF;
            return t > 0 && t < 125 ? t : (float?)null;
        }

        public void Close()
        {
            lock (_lock)
            {
                try { if (_duty0 >= 0 || _duty1 >= 0) RestoreAuto(); } catch { }
            }
        }
    }
}
