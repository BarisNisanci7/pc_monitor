using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
using Microsoft.Win32.SafeHandles;

namespace PcmBridge
{
    /// <summary>
    /// Gigabyte RGB Fusion 2 USB controller (ITE IT8297 / IT5702 / IT5711, VID 048D) found on
    /// AORUS / Gigabyte desktop boards. Talks 64-byte HID feature reports with report id 0xCC on the
    /// vendor collection (usage page 0xFF89), following OpenRGB's GigabyteRGBFusion2USBController:
    /// one effect packet per zone register (0x20-0x27, plus 0x90-0x92 on IT5711), then 0x28 to apply.
    /// Needs no administrator rights. Gigabyte Control Center and Windows Dynamic Lighting can switch
    /// the chip to LampArray mode, in which it accepts effect packets but does not show them, and they
    /// leave it that way when they close. There are two switches for it: the vendor command 0x48, and
    /// the standard "autonomous mode" of the chip's separate LampArray interface (HID usage page 0x59).
    /// <see cref="Set"/> and <see cref="Hold"/> take the lights back, see <see cref="Claim"/>.
    /// </summary>
    internal sealed class RgbFusion2 : IDisposable
    {
        private const byte ReportId = 0xCC;
        private const ushort Vid = 0x048D;
        private static readonly ushort[] Pids = { 0x5711, 0x5702, 0x8297, 0x8950 };

        private const byte EffectStatic = 1;
        private const byte EffectColorCycle = 4;
        /// <summary>
        /// Colour cycle for speeds 1 (slow) to 5 (fast): ms spent on each colour, within OpenRGB's range
        /// (300-1200), and how much of that is the fade to the next one. OpenRGB always fades for 200 ms
        /// less; at the fast end that leaves so little that the colours jump, so there the fade fills it.
        /// </summary>
        private static readonly int[] CyclePeriods = { 1200, 900, 700, 500, 300 };
        private static readonly int[] CycleFades = { 1000, 700, 500, 500, 300 };

        public const int BrightnessMax = 10;

        private readonly object _lock = new object();
        private SafeFileHandle _h;
        private int _len = 65;
        private SafeFileHandle _lamp; // the LampArray interface, when the chip has one
        private byte[] _autonomous;   // its "the device runs its own effects" report
        private bool _lampArray;     // the firmware knows the LampArray switch (0x48)
        private bool _applied;       // the user's lighting has been sent at least once
        private int _claimedAt;
        private int _setAt;          // when the last colour was sent
        private const int ClaimEveryMs = 2000;
        private const int FadeGapMs = 500; // colours closer together than this belong to one fade
        public ushort Pid { get; private set; }
        public bool Supported => _h != null && !_h.IsInvalid;
        public string Product { get; private set; }
        public string Message { get; private set; }

        // Last applied state (shown back to the UI).
        public int R { get; private set; } = 255;
        public int G { get; private set; } = 255;
        public int B { get; private set; } = 255;
        public int Brightness { get; private set; } = BrightnessMax;
        public bool Rainbow { get; private set; }

        public RgbFusion2()
        {
            try { Open(); }
            catch (Exception ex) { Close(); Message = "RGB Fusion denetleyicisi açılamadı: " + ex.Message; }
        }

        private void Open()
        {
            foreach (string path in HidPaths())
            {
                string lower = path.ToLowerInvariant();
                ushort pid = 0;
                foreach (ushort p in Pids)
                    if (lower.Contains(string.Format("vid_{0:x4}&pid_{1:x4}", Vid, p))) { pid = p; break; }
                if (pid == 0) continue;

                var h = CreateFile(path, GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, IntPtr.Zero, OPEN_EXISTING, 0, IntPtr.Zero);
                if (h.IsInvalid) continue;
                if (!HidD_GetPreparsedData(h, out IntPtr pre)) { h.Dispose(); continue; }
                HIDP_CAPS caps;
                try { HidP_GetCaps(pre, out caps); }
                finally { HidD_FreePreparsedData(pre); }
                if (caps.UsagePage == LampPage && _lamp == null)
                {
                    _autonomous = AutonomousReport(h, caps.FeatureReportByteLength);
                    if (_autonomous != null) { _lamp = h; continue; }
                }
                if (_h != null || caps.UsagePage != 0xFF89 || caps.FeatureReportByteLength < 64) { h.Dispose(); continue; }

                _h = h;
                _len = caps.FeatureReportByteLength;
                Pid = pid;
            }
            if (_h != null) Init();
        }

        /// <summary>The report that sets AutonomousMode = 1, or null when the interface has none.</summary>
        private static byte[] AutonomousReport(SafeFileHandle h, int length)
        {
            if (length < 2 || !HidD_GetPreparsedData(h, out IntPtr pre)) return null;
            try
            {
                var caps = new byte[ValueCapsSize];
                ushort count = 1;
                if (HidP_GetSpecificValueCaps(HidP_Feature, LampPage, 0, LampAutonomousMode, caps, ref count, pre) != HIDP_STATUS_SUCCESS || count == 0) return null;
                var report = new byte[length];
                report[0] = caps[2]; // HIDP_VALUE_CAPS.ReportID
                return HidP_SetUsageValue(HidP_Feature, LampPage, 0, LampAutonomousMode, 1, pre, report, report.Length) == HIDP_STATUS_SUCCESS ? report : null;
            }
            finally { HidD_FreePreparsedData(pre); }
        }

        private void Init()
        {
            // The product name lives at byte 12 on every IT8297-family chip.
            byte[] info = ReadInfo();
            if (info != null)
            {
                int end = 12;
                while (end < Math.Min(info.Length, 12 + 28) && info[end] != 0) end++;
                Product = System.Text.Encoding.ASCII.GetString(info, 12, end - 12).Trim();
                _lampArray = (info[11] & 0x02) != 0;
            }
            Send(0x31, 0x00); // music "beat" mode off
        }

        /// <summary>The chip's hardware info (0x60), or null when it does not answer.</summary>
        private byte[] ReadInfo()
        {
            Send(0x60, 0x00);
            byte[] info = new byte[_len];
            info[0] = ReportId;
            return HidD_GetFeature(_h, info, info.Length) ? info : null;
        }

        /// <summary>Makes the chip show effect packets again after another program changed its mode.</summary>
        private void Claim()
        {
            // After Gigabyte Control Center closes, an IT5711 accepts every colour and shows none of
            // them until it is asked for its info, even with both switches below set back.
            ReadInfo();
            if (_lampArray) Send(0x48, 0x00);
            // Not fatal when it fails: the effects themselves go through the other interface.
            if (_lamp != null) HidD_SetFeature(_lamp, _autonomous, _autonomous.Length);
            Send(0x31, 0x00);
            _claimedAt = Environment.TickCount;
        }

        /// <summary>
        /// Takes the lights back if another program took them. A colour cycle is not written again
        /// because that would restart it; only the mode is. Does nothing until lighting was chosen.
        /// </summary>
        public void Hold()
        {
            lock (_lock)
            {
                // A running fade claims the chip itself; a full write would show as a hitch in it.
                if (!Supported || !_applied || Fading) return;
                Claim();
                if (!Rainbow) Set(R, G, B, Brightness, false);
            }
        }

        /// <summary>Colours are arriving one after another.</summary>
        private bool Fading => _applied && !Rainbow && unchecked(Environment.TickCount - _setAt) < FadeGapMs;

        /// <summary>
        /// Static colour (or colour cycle) on every zone. brightness 0..BrightnessMax, 0 = off;
        /// speed 1..5 is for the colour cycle.
        /// </summary>
        public void Set(int r, int g, int b, int brightness, bool rainbow, int speed = 3)
        {
            if (!Supported) throw new InvalidOperationException("RGB Fusion denetleyicisi bulunamadı");
            r = Clamp(r, 0, 255); g = Clamp(g, 0, 255); b = Clamp(b, 0, 255);
            brightness = Clamp(brightness, 0, BrightnessMax);
            byte level = (byte)(brightness * 255 / BrightnessMax);
            lock (_lock)
            {
                // A step of a fade skips the settling time. Every zone still gets its own packet: the
                // IT5711 accepts one packet addressed to all zones (as OpenRGB sends) but does not show it.
                bool step = Fading && !rainbow;
                bool claim = !_applied || unchecked(Environment.TickCount - _claimedAt) >= ClaimEveryMs;
                if (claim) Claim();
                // Let ARGB strips follow the effect registers (clears the "built-in effect disabled" bits).
                if (claim || !step) Send(0x32, 0x00);
                if (!step) Thread.Sleep(50);
                int zones = Pid == 0x5711 ? 11 : 8;
                uint mask = (1u << zones) - 1;
                for (int led = 0; led < zones; led++)
                {
                    byte[] p = new byte[_len];
                    p[0] = ReportId;
                    p[1] = (byte)(led < 8 ? 0x20 + led : 0x90 + (led - 8));
                    PutU32(p, 2, 1u << led);
                    p[11] = rainbow ? EffectColorCycle : EffectStatic;
                    p[12] = level;
                    p[13] = 0;
                    PutU32(p, 14, (uint)((r << 16) | (g << 8) | b));
                    if (rainbow)
                    {
                        int cycle = Clamp(speed, 1, CyclePeriods.Length) - 1;
                        PutU16(p, 22, CyclePeriods[cycle]);
                        PutU16(p, 24, CycleFades[cycle]);
                        p[30] = 7;
                    }
                    Write(p);
                }
                byte[] apply = new byte[_len];
                apply[0] = ReportId;
                apply[1] = 0x28;
                PutU32(apply, 2, mask);
                Write(apply);
                R = r; G = g; B = b; Brightness = brightness; Rainbow = rainbow;
                _applied = true;
                _setAt = Environment.TickCount;
            }
        }

        private void Send(byte cmd, byte a)
        {
            byte[] p = new byte[_len];
            p[0] = ReportId; p[1] = cmd; p[2] = a;
            Write(p);
        }

        private void Write(byte[] p)
        {
            if (!HidD_SetFeature(_h, p, p.Length))
                throw new IOException("HID yazılamadı: " + new Win32Exception(Marshal.GetLastWin32Error()).Message);
        }

        private static void PutU32(byte[] p, int o, uint v) { p[o] = (byte)v; p[o + 1] = (byte)(v >> 8); p[o + 2] = (byte)(v >> 16); p[o + 3] = (byte)(v >> 24); }
        private static void PutU16(byte[] p, int o, int v) { p[o] = (byte)v; p[o + 1] = (byte)(v >> 8); }
        private static int Clamp(int v, int lo, int hi) => v < lo ? lo : v > hi ? hi : v;

        public void Close()
        {
            try { _h?.Dispose(); } catch { }
            try { _lamp?.Dispose(); } catch { }
            _h = _lamp = null;
        }
        public void Dispose() => Close();

        // ---- Win32 HID enumeration ----

        /// <summary>Device paths of every present HID interface (shared with <see cref="MysticLight"/>).</summary>
        internal static IEnumerable<string> HidPaths()
        {
            HidD_GetHidGuid(out Guid guid);
            IntPtr set = SetupDiGetClassDevs(ref guid, IntPtr.Zero, IntPtr.Zero, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
            if (set == new IntPtr(-1)) yield break;
            try
            {
                var ifd = new SP_DEVICE_INTERFACE_DATA { cbSize = Marshal.SizeOf(typeof(SP_DEVICE_INTERFACE_DATA)) };
                for (uint i = 0; SetupDiEnumDeviceInterfaces(set, IntPtr.Zero, ref guid, i, ref ifd); i++)
                {
                    SetupDiGetDeviceInterfaceDetail(set, ref ifd, IntPtr.Zero, 0, out int need, IntPtr.Zero);
                    if (need <= 0) continue;
                    IntPtr buf = Marshal.AllocHGlobal(need);
                    try
                    {
                        Marshal.WriteInt32(buf, IntPtr.Size == 8 ? 8 : 6);
                        if (!SetupDiGetDeviceInterfaceDetail(set, ref ifd, buf, need, out _, IntPtr.Zero)) continue;
                        string path = Marshal.PtrToStringUni(buf + 4);
                        if (path != null) yield return path;
                    }
                    finally { Marshal.FreeHGlobal(buf); }
                }
            }
            finally { SetupDiDestroyDeviceInfoList(set); }
        }

        private const uint GENERIC_READ = 0x80000000, GENERIC_WRITE = 0x40000000;
        private const uint FILE_SHARE_READ = 1, FILE_SHARE_WRITE = 2, OPEN_EXISTING = 3;
        private const int DIGCF_PRESENT = 2, DIGCF_DEVICEINTERFACE = 0x10;

        [StructLayout(LayoutKind.Sequential)]
        private struct SP_DEVICE_INTERFACE_DATA { public int cbSize; public Guid InterfaceClassGuid; public int Flags; public IntPtr Reserved; }

        [StructLayout(LayoutKind.Sequential)]
        private struct HIDP_CAPS
        {
            public ushort Usage, UsagePage, InputReportByteLength, OutputReportByteLength, FeatureReportByteLength;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 17)] public ushort[] Reserved;
            public ushort NumberLinkCollectionNodes, NumberInputButtonCaps, NumberInputValueCaps, NumberInputDataIndices,
                NumberOutputButtonCaps, NumberOutputValueCaps, NumberOutputDataIndices,
                NumberFeatureButtonCaps, NumberFeatureValueCaps, NumberFeatureDataIndices;
        }

        [DllImport("hid.dll")] private static extern void HidD_GetHidGuid(out Guid g);
        [DllImport("hid.dll", SetLastError = true)] private static extern bool HidD_GetPreparsedData(SafeFileHandle h, out IntPtr data);
        [DllImport("hid.dll")] private static extern bool HidD_FreePreparsedData(IntPtr data);
        [DllImport("hid.dll")] private static extern int HidP_GetCaps(IntPtr data, out HIDP_CAPS caps);
        private const ushort LampPage = 0x59, LampAutonomousMode = 0x71;
        private const int HidP_Feature = 2, HIDP_STATUS_SUCCESS = 0x00110000, ValueCapsSize = 72;

        [DllImport("hid.dll")] private static extern int HidP_GetSpecificValueCaps(int type, ushort page, ushort collection, ushort usage, [Out] byte[] caps, ref ushort count, IntPtr data);
        [DllImport("hid.dll")] private static extern int HidP_SetUsageValue(int type, ushort page, ushort collection, ushort usage, uint value, IntPtr data, [In, Out] byte[] report, int length);
        [DllImport("hid.dll", SetLastError = true)] private static extern bool HidD_SetFeature(SafeFileHandle h, byte[] buf, int len);
        [DllImport("hid.dll", SetLastError = true)] private static extern bool HidD_GetFeature(SafeFileHandle h, byte[] buf, int len);
        [DllImport("setupapi.dll", SetLastError = true)] private static extern IntPtr SetupDiGetClassDevs(ref Guid g, IntPtr e, IntPtr w, int flags);
        [DllImport("setupapi.dll", SetLastError = true)] private static extern bool SetupDiEnumDeviceInterfaces(IntPtr set, IntPtr dev, ref Guid g, uint i, ref SP_DEVICE_INTERFACE_DATA d);
        [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)] private static extern bool SetupDiGetDeviceInterfaceDetail(IntPtr set, ref SP_DEVICE_INTERFACE_DATA d, IntPtr detail, int size, out int need, IntPtr info);
        [DllImport("setupapi.dll")] private static extern bool SetupDiDestroyDeviceInfoList(IntPtr set);
        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] private static extern SafeFileHandle CreateFile(string name, uint access, uint share, IntPtr sa, uint disp, uint flags, IntPtr tmpl);
    }
}
