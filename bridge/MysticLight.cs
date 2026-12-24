using System;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

namespace PcmBridge
{
    /// <summary>
    /// MSI Mystic Light USB controller on MSI desktop boards (VID 1462 with the board id as PID, or the shared
    /// VID 0DB0 / PID 0076 whose serial starts with the board id). Uses the zone protocol of feature report 0x52,
    /// whose length tells the layout: 185, 162 or 112 bytes (as OpenRGB's MSIMotherboard185/162/112 controllers).
    /// Every zone record is 10 bytes: effect, R, G, B, speed+brightness flags, R2, G2, B2, colour flags, padding.
    /// The last byte is the save flag; it is always sent as 0, so nothing is written to the controller's flash
    /// and the board returns to its stored (MSI Center) lighting after a power cycle.
    /// The newer 761-byte protocol (reports 0x50 / 0x51, X870 / Z890 boards) is not handled here.
    /// Needs no administrator rights. MSI Center's Mystic Light service may write its own colours back.
    /// </summary>
    internal sealed class MysticLight : IDisposable
    {
        private const byte ReportId = 0x52;
        private const ushort VidMsi = 0x1462, VidCommon = 0x0DB0, PidCommon = 0x0076;

        private const byte EffectStatic = 1;
        private const byte EffectRainbowWave = 26;
        private const byte FlagCustomColor = 0x80;           // colour flags: use the zone's own colour
        private const byte FlagSyncJrgb = 0x80;              // speed/brightness flags of on-board zone 0
        private const byte FlagSyncJpipe = 0x30;             // colour flags of on-board zone 0 (JPIPE1 | JPIPE2)
        /// <summary>The controller's slow / medium / fast (0-2) for speeds 1 (slow) to 5 (fast).</summary>
        private static readonly int[] WaveSpeeds = { 0, 0, 1, 2, 2 };

        public const int BrightnessMax = 10;

        private sealed class Layout
        {
            public int Length;      // bytes of report 0x52 including the report id
            public int OnBoard0;    // offset of on-board zone 0 (sync master)
            public int[] Zones;     // offsets of the colour zones written (Corsair / OuterLL120 are left alone)
        }

        private static readonly Layout[] Layouts =
        {
            new Layout { Length = 185, OnBoard0 = 74, Zones = new[] { 1, 11, 21, 31, 42, 74, 84, 94, 104, 114, 124, 134, 144, 154, 164, 174 } },
            new Layout { Length = 162, OnBoard0 = 41, Zones = new[] { 1, 11, 41, 51, 61, 71, 81, 91, 101, 111, 121, 131, 141, 151 } },
            new Layout { Length = 112, OnBoard0 = 41, Zones = new[] { 1, 11, 41, 51, 61, 71, 81, 91, 101 } },
        };

        private readonly object _lock = new object();
        private SafeFileHandle _h;
        private int _featLen;
        private Layout _layout;

        public bool Supported => _h != null && !_h.IsInvalid && _layout != null;
        public string Product { get; private set; }
        public string Message { get; private set; }

        public int R { get; private set; } = 255;
        public int G { get; private set; } = 255;
        public int B { get; private set; } = 255;
        public int Brightness { get; private set; } = BrightnessMax;
        public bool Rainbow { get; private set; }

        public MysticLight()
        {
            try { Open(); }
            catch (Exception ex) { Close(); Message = "Mystic Light denetleyicisi açılamadı: " + ex.Message; }
        }

        private void Open()
        {
            foreach (string path in RgbFusion2.HidPaths())
            {
                string lower = path.ToLowerInvariant();
                bool common = lower.Contains(string.Format("vid_{0:x4}&pid_{1:x4}", VidCommon, PidCommon));
                if (!common && !lower.Contains(string.Format("vid_{0:x4}&", VidMsi))) continue;

                var h = CreateFile(path, GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, IntPtr.Zero, OPEN_EXISTING, 0, IntPtr.Zero);
                if (h.IsInvalid) continue;
                if (!HidD_GetPreparsedData(h, out IntPtr pre)) { h.Dispose(); continue; }
                HIDP_CAPS caps;
                try { HidP_GetCaps(pre, out caps); }
                finally { HidD_FreePreparsedData(pre); }
                if (caps.UsagePage != 0x0001 || caps.FeatureReportByteLength < 112) { h.Dispose(); continue; }

                byte[] cur = new byte[caps.FeatureReportByteLength];
                int n = GetFeature(h, cur);
                Layout layout = null;
                foreach (Layout l in Layouts)
                    if (n == l.Length || n == l.Length + 1) { layout = l; break; }
                if (layout == null)
                {
                    h.Dispose();
                    Message = n > 0
                        ? "MSI Mystic Light bulundu ama protokolü desteklenmiyor (0x52 raporu " + n + " bayt)"
                        : "MSI Mystic Light bulundu ama 0x52 raporu okunamadı (761 baytlık yeni protokol olabilir)";
                    continue;
                }

                _h = h;
                _featLen = caps.FeatureReportByteLength;
                _layout = layout;
                Message = null;
                Product = "Mystic Light" + BoardId(h);
                ReadState(cur);
                return;
            }
        }

        /// <summary>" (MS-7E16)" from the serial ("7E16...") or the PID; empty when neither names a board.</summary>
        private static string BoardId(SafeFileHandle h)
        {
            byte[] s = new byte[256];
            if (!HidD_GetSerialNumberString(h, s, s.Length)) return "";
            string serial = System.Text.Encoding.Unicode.GetString(s).TrimEnd('\0');
            if (serial.Length >= 4 && ushort.TryParse(serial.Substring(0, 4), System.Globalization.NumberStyles.HexNumber, null, out _))
                return " (MS-" + serial.Substring(0, 4).ToUpperInvariant() + ")";
            return "";
        }

        /// <summary>Shows the first zone's current colour, so the UI starts from what the board displays.</summary>
        private void ReadState(byte[] cur)
        {
            int o = _layout.Zones[0];
            R = cur[o + 1]; G = cur[o + 2]; B = cur[o + 3];
            int level = (cur[o + 4] >> 2) & 0x1F;
            Brightness = Math.Min(BrightnessMax, level);
            Rainbow = cur[o] == EffectRainbowWave;
        }

        /// <summary>
        /// Static colour (or rainbow wave) on every colour zone. brightness 0..BrightnessMax, 0 = off;
        /// speed 1..5 is for the wave.
        /// </summary>
        public void Set(int r, int g, int b, int brightness, bool rainbow, int speed = 3)
        {
            if (!Supported) throw new InvalidOperationException("Mystic Light denetleyicisi bulunamadı");
            r = Clamp(r, 0, 255); g = Clamp(g, 0, 255); b = Clamp(b, 0, 255);
            brightness = Clamp(brightness, 0, BrightnessMax);
            lock (_lock)
            {
                byte[] cur = new byte[_featLen];
                int n = GetFeature(_h, cur);
                if (n < _layout.Length)
                    throw new IOException("Mystic Light ayarı okunamadı" + (n < 0 ? ": " + new Win32Exception(-n).Message : ""));
                int save = _layout.Length - 1;
                cur[save] = 0;

                byte[] next = (byte[])cur.Clone();
                byte effect = rainbow ? EffectRainbowWave : EffectStatic;
                int wave = WaveSpeeds[Clamp(speed, 1, WaveSpeeds.Length) - 1];
                foreach (int o in _layout.Zones)
                {
                    next[o] = effect;
                    next[o + 1] = (byte)r; next[o + 2] = (byte)g; next[o + 3] = (byte)b;
                    int speedBits = rainbow ? wave : next[o + 4] & 0x03;
                    next[o + 4] = (byte)((next[o + 4] & FlagSyncJrgb) | (brightness << 2) | speedBits);
                    next[o + 5] = (byte)r; next[o + 6] = (byte)g; next[o + 7] = (byte)b;
                    next[o + 8] = rainbow ? (byte)(next[o + 8] & ~FlagCustomColor) : (byte)(next[o + 8] | FlagCustomColor);
                }
                // Effects above "lightning" run in sync from on-board zone 0; static ones are per zone.
                int ob = _layout.OnBoard0;
                if (rainbow) { next[ob + 4] |= FlagSyncJrgb; next[ob + 8] |= FlagSyncJpipe; }
                else { next[ob + 4] &= unchecked((byte)~FlagSyncJrgb); next[ob + 8] &= unchecked((byte)~FlagSyncJpipe); }
                next[save] = 0;

                // MSI's own software sends the previous state, then the new one; the firmware expects the pair.
                Write(cur);
                Write(next);
                R = r; G = g; B = b; Brightness = brightness; Rainbow = rainbow;
            }
        }

        private void Write(byte[] p)
        {
            p[0] = ReportId;
            if (!HidD_SetFeature(_h, p, p.Length))
                throw new IOException("HID yazılamadı: " + new Win32Exception(Marshal.GetLastWin32Error()).Message);
        }

        /// <summary>Reads report 0x52; returns the byte count the device sent, or -Win32 error.</summary>
        private static int GetFeature(SafeFileHandle h, byte[] buf)
        {
            Array.Clear(buf, 0, buf.Length);
            buf[0] = ReportId;
            if (DeviceIoControl(h, IOCTL_HID_GET_FEATURE, buf, 1, buf, buf.Length, out int got, IntPtr.Zero)) return got;
            return -Marshal.GetLastWin32Error();
        }

        private static int Clamp(int v, int lo, int hi) => v < lo ? lo : v > hi ? hi : v;

        public void Close() { try { _h?.Dispose(); } catch { } _h = null; }
        public void Dispose() => Close();

        private const uint IOCTL_HID_GET_FEATURE = 0x000B0192;
        private const uint GENERIC_READ = 0x80000000, GENERIC_WRITE = 0x40000000;
        private const uint FILE_SHARE_READ = 1, FILE_SHARE_WRITE = 2, OPEN_EXISTING = 3;

        [StructLayout(LayoutKind.Sequential)]
        private struct HIDP_CAPS
        {
            public ushort Usage, UsagePage, InputReportByteLength, OutputReportByteLength, FeatureReportByteLength;
            [MarshalAs(UnmanagedType.ByValArray, SizeConst = 17)] public ushort[] Reserved;
            public ushort NumberLinkCollectionNodes, NumberInputButtonCaps, NumberInputValueCaps, NumberInputDataIndices,
                NumberOutputButtonCaps, NumberOutputValueCaps, NumberOutputDataIndices,
                NumberFeatureButtonCaps, NumberFeatureValueCaps, NumberFeatureDataIndices;
        }

        [DllImport("hid.dll", SetLastError = true)] private static extern bool HidD_GetPreparsedData(SafeFileHandle h, out IntPtr data);
        [DllImport("hid.dll")] private static extern bool HidD_FreePreparsedData(IntPtr data);
        [DllImport("hid.dll")] private static extern int HidP_GetCaps(IntPtr data, out HIDP_CAPS caps);
        [DllImport("hid.dll", SetLastError = true)] private static extern bool HidD_SetFeature(SafeFileHandle h, byte[] buf, int len);
        [DllImport("hid.dll", SetLastError = true)] private static extern bool HidD_GetSerialNumberString(SafeFileHandle h, byte[] buf, int len);
        [DllImport("kernel32.dll", SetLastError = true)] private static extern bool DeviceIoControl(SafeFileHandle h, uint code, byte[] inBuf, int inLen, byte[] outBuf, int outLen, out int returned, IntPtr overlapped);
        [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] private static extern SafeFileHandle CreateFile(string name, uint access, uint share, IntPtr sa, uint disp, uint flags, IntPtr tmpl);
    }
}
