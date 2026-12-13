using System;
using System.Collections.Generic;
using LibreHardwareMonitor.PawnIo;

namespace PcmBridge
{
    /// <summary>
    /// Precision Boost limits read from the AMD SMU power metrics (PM) table through PawnIO's
    /// RyzenSMU module (LibreHardwareMonitor ships it but has no layout for newer tables).
    /// Read-only. Offsets are used only for table versions whose layout was verified on real
    /// hardware (limit stays constant, value tracks an all-core load); any other version reports
    /// nothing rather than guessing.
    /// </summary>
    internal sealed class AmdPmTable : IDisposable
    {
        public struct Pair
        {
            public float Limit, Value;
        }

        private sealed class Layout
        {
            public int Ppt, Tdc, Thm, Edc; // byte offset of each limit; the live value follows it (+4)
        }

        // 0x00620205: Granite Ridge (Ryzen 9000), verified on a Ryzen 9 9950X3D.
        private static readonly Dictionary<uint, Layout> Layouts = new Dictionary<uint, Layout>
        {
            { 0x00620205, new Layout { Ppt = 0x008, Tdc = 0x020, Thm = 0x028, Edc = 0x0FC } },
        };

        private readonly object _lock = new object();
        private RyzenSmu _smu;
        private readonly Layout _layout;

        public uint TableVersion { get; }
        public bool Supported => _smu != null && _layout != null;
        public string Message { get; }

        public Pair Ppt, Tdc, Thm, Edc;
        public bool HasValues { get; private set; }

        public AmdPmTable(bool elevated)
        {
            if (!elevated) return;
            try
            {
                _smu = new RyzenSmu();
                _smu.ResolvePmTable(out uint version, out uint _);
                TableVersion = version;
                if (!Layouts.TryGetValue(version, out _layout))
                    Message = string.Format("PBO limitleri: PM tablo sürümü 0x{0:X8} henüz desteklenmiyor", version);
            }
            catch
            {
                // Not an AMD Zen CPU, or PawnIO is missing: no limits.
                Close();
            }
            if (_layout == null) Close();
        }

        public void Update()
        {
            if (!Supported) return;
            lock (_lock)
            {
                try
                {
                    _smu.UpdatePmTable();
                    int floats = Math.Max(Math.Max(_layout.Ppt, _layout.Tdc), Math.Max(_layout.Thm, _layout.Edc)) / 4 + 2;
                    long[] q = _smu.ReadPmTable((floats + 1) / 2);
                    Ppt = Read(q, _layout.Ppt);
                    Tdc = Read(q, _layout.Tdc);
                    Thm = Read(q, _layout.Thm);
                    Edc = Read(q, _layout.Edc);
                    HasValues = Ppt.Limit > 0;
                }
                catch
                {
                    HasValues = false;
                }
            }
        }

        private static Pair Read(long[] q, int offset) => new Pair { Limit = Float(q, offset / 4), Value = Float(q, offset / 4 + 1) };

        private static float Float(long[] q, int i)
        {
            if (i / 2 >= q.Length) return 0;
            uint raw = (uint)(i % 2 == 0 ? q[i / 2] : q[i / 2] >> 32);
            float f = BitConverter.ToSingle(BitConverter.GetBytes(raw), 0);
            return float.IsNaN(f) || float.IsInfinity(f) ? 0 : f;
        }

        public void Close()
        {
            try { _smu?.Close(); } catch { }
            _smu = null;
        }

        public void Dispose() => Close();
    }
}
