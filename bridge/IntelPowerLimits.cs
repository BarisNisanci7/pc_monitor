using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using LibreHardwareMonitor.PawnIo;

namespace PcmBridge
{
    /// <summary>
    /// Intel package power limits (PL1 / PL2 with the PL1 time window), thermal limit and the
    /// reasons the CPU is currently held back. Read-only.
    /// The package enforces the lower of two copies of the limits: the RAPL MSR (0x610, via
    /// PawnIO's IntelMSR) and the MMIO copy at MCHBAR + 0x59A0 (via PawnIO's IntelMCHBAR, shipped
    /// with the bridge). Laptops (Intel DTT, OEM tools) often lower only the MMIO copy.
    /// If neither explains what the CPU does, a flat package power under full load well below the
    /// limit is reported as the observed cap (some machines limit power through the EC as well).
    /// </summary>
    internal sealed class IntelPowerLimits : IDisposable
    {
        private const uint MSR_RAPL_POWER_UNIT = 0x606;
        private const uint MSR_PKG_POWER_LIMIT = 0x610;
        private const uint MSR_PKG_ENERGY_STATUS = 0x611;
        private const uint MSR_TEMPERATURE_TARGET = 0x1A2;
        private const uint IA32_PACKAGE_THERM_STATUS = 0x1B1;
        private const uint MSR_CORE_PERF_LIMIT_REASONS = 0x64F;
        private const long MCHBAR_PKG_POWER_LIMIT = 0x59A0; // same layout as MSR 0x610

        public struct Decoded
        {
            public float Pl1W, Pl2W, Pl1WindowS;
            public bool Pl1Enabled, Pl2Enabled, Locked;
        }

        private readonly object _lock = new object();
        private IntelMsr _msr;
        private PawnIo _mchbar;
        private double _powerUnit, _energyUnit, _timeUnit;
        private uint _lastEnergy;
        private long _lastTicks;

        public bool Supported => _msr != null;
        public bool HasValues { get; private set; }
        /// <summary>Effective limits: the lower of the MSR and MMIO copies.</summary>
        public Decoded Limits;
        public Decoded? MsrLimits, MmioLimits;
        /// <summary>Limits the laptop EC holds (OEM power mode), set by the caller before Update.</summary>
        public float? OemPl1W, OemPl2W;
        /// <summary>Package power held flat under full load well below the limit (W), else null.</summary>
        public float? ObservedCapW { get; private set; }
        private readonly Queue<float> _fullLoadPower = new Queue<float>();
        private const int ObserveSamples = 20; // ~20 s at 1 Hz
        public float PackageW, TjMax, TempC;
        public readonly List<string> Reasons = new List<string>();

        public IntelPowerLimits(bool elevated)
        {
            if (!elevated) return;
            try
            {
                _msr = new IntelMsr();
                if (!_msr.ReadMsr(MSR_RAPL_POWER_UNIT, out ulong units) || units == 0) { Close(); return; }
                DecodeUnits(units, out _powerUnit, out _energyUnit, out _timeUnit);
            }
            catch
            {
                // Not an Intel CPU (the module refuses to load), or PawnIO is missing.
                Close();
                return;
            }
            try
            {
                // LoadModuleFromResource is internal to LibreHardwareMonitorLib 0.9.6; if a future
                // version changes it we simply run without the MMIO copy.
                var load = typeof(PawnIo).GetMethod("LoadModuleFromResource",
                    System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.Static);
                _mchbar = load?.Invoke(null, new object[] { typeof(IntelPowerLimits).Assembly, "PcmBridge.PawnIo.IntelMCHBAR.bin" }) as PawnIo;
                if (_mchbar != null && !_mchbar.IsLoaded) { _mchbar.Close(); _mchbar = null; }
            }
            catch
            {
                _mchbar = null; // unsupported chipset / MCHBAR disabled: MSR limits only
            }
        }

        /// <summary>Lower of the two copies; a disabled or zero copy does not count.</summary>
        public static Decoded Effective(Decoded msr, Decoded? mmio)
        {
            if (mmio == null) return msr;
            Decoded m = mmio.Value, r = msr;
            if (m.Pl1Enabled && m.Pl1W > 0 && (!r.Pl1Enabled || r.Pl1W <= 0 || m.Pl1W < r.Pl1W))
            {
                r.Pl1W = m.Pl1W; r.Pl1WindowS = m.Pl1WindowS; r.Pl1Enabled = true;
            }
            if (m.Pl2Enabled && m.Pl2W > 0 && (!r.Pl2Enabled || r.Pl2W <= 0 || m.Pl2W < r.Pl2W))
            {
                r.Pl2W = m.Pl2W; r.Pl2Enabled = true;
            }
            r.Locked = msr.Locked || m.Locked;
            return r;
        }

        /// <summary>
        /// Flat package power under sustained full load, clearly below the effective PL1 and with
        /// thermal headroom: the CPU is being held at a limit that is not in either register.
        /// </summary>
        public static float? DetectObservedCap(IReadOnlyCollection<float> fullLoadPower, float pl1W, float tempC, float tjMax)
        {
            if (fullLoadPower.Count < ObserveSamples) return null;
            float mean = fullLoadPower.Average();
            double sd = Math.Sqrt(fullLoadPower.Select(p => (p - mean) * (p - mean)).Average());
            if (mean < 10 || sd > 1.5) return null;
            if (pl1W > 0 && mean > pl1W * 0.9f) return null;
            if (tjMax > 0 && tempC > tjMax - 8) return null;
            return (float)Math.Round(mean);
        }

        private Decoded? ReadMmio()
        {
            if (_mchbar == null) return null;
            try
            {
                long lo = _mchbar.Execute("ioctl_read_dword", new[] { MCHBAR_PKG_POWER_LIMIT }, 1)[0];
                long hi = _mchbar.Execute("ioctl_read_dword", new[] { MCHBAR_PKG_POWER_LIMIT + 4 }, 1)[0];
                ulong v = ((ulong)(uint)hi << 32) | (uint)lo;
                if (v == 0 || v == ulong.MaxValue) return null;
                return DecodeLimit(v, _powerUnit, _timeUnit);
            }
            catch
            {
                return null;
            }
        }

        public static void DecodeUnits(ulong units, out double power, out double energy, out double time)
        {
            power = 1.0 / (1 << (int)(units & 0xF));
            energy = 1.0 / (1L << (int)((units >> 8) & 0x1F));
            time = 1.0 / (1 << (int)((units >> 16) & 0xF));
        }

        /// <summary>MSR_PKG_POWER_LIMIT: PL1 bits 14:0 (+15 enable, 23:17 window), PL2 bits 46:32 (+47 enable), lock bit 63.</summary>
        public static Decoded DecodeLimit(ulong v, double powerUnit, double timeUnit)
        {
            uint y = (uint)(v >> 17) & 0x1F, z = (uint)(v >> 22) & 0x3;
            return new Decoded
            {
                Pl1W = (float)((v & 0x7FFF) * powerUnit),
                Pl1Enabled = (v & (1UL << 15)) != 0,
                Pl1WindowS = (float)(Math.Pow(2, y) * (1 + z / 4.0) * timeUnit),
                Pl2W = (float)(((v >> 32) & 0x7FFF) * powerUnit),
                Pl2Enabled = (v & (1UL << 47)) != 0,
                Locked = (v & (1UL << 63)) != 0,
            };
        }

        /// <summary>MSR_CORE_PERF_LIMIT_REASONS status bits (low word).</summary>
        public static List<string> DecodeReasons(ulong v)
        {
            var r = new List<string>();
            if ((v & (1UL << 0)) != 0) r.Add("prochot");
            if ((v & (1UL << 1)) != 0) r.Add("thermal");
            if ((v & (1UL << 10)) != 0) r.Add("pl1");
            if ((v & (1UL << 11)) != 0) r.Add("pl2");
            return r;
        }

        /// <param name="cpuLoad">Total CPU load (%) from the sensor library, if known.</param>
        public void Update(float? cpuLoad = null)
        {
            if (!Supported) return;
            lock (_lock)
            {
                try
                {
                    if (!_msr.ReadMsr(MSR_PKG_POWER_LIMIT, out ulong limit)) { HasValues = false; return; }
                    MsrLimits = DecodeLimit(limit, _powerUnit, _timeUnit);
                    MmioLimits = ReadMmio();
                    Limits = Effective(MsrLimits.Value, MmioLimits);
                    if (OemPl1W > 0 && (Limits.Pl1W <= 0 || OemPl1W < Limits.Pl1W)) Limits.Pl1W = OemPl1W.Value;
                    if (OemPl2W > 0 && (Limits.Pl2W <= 0 || OemPl2W < Limits.Pl2W)) Limits.Pl2W = OemPl2W.Value;

                    if (_msr.ReadMsr(MSR_TEMPERATURE_TARGET, out ulong target))
                    {
                        float tj = (target >> 16) & 0xFF;
                        float offset = (target >> 24) & 0x3F;
                        TjMax = tj - offset;
                        if (_msr.ReadMsr(IA32_PACKAGE_THERM_STATUS, out ulong therm) && (therm & (1UL << 31)) != 0)
                            TempC = tj - ((therm >> 16) & 0x7F);
                    }

                    // Package power from the energy counter (32-bit, wraps).
                    long now = Stopwatch.GetTimestamp();
                    if (_msr.ReadMsr(MSR_PKG_ENERGY_STATUS, out ulong energy))
                    {
                        uint e = (uint)energy;
                        if (_lastTicks != 0)
                        {
                            double dt = (now - _lastTicks) / (double)Stopwatch.Frequency;
                            if (dt > 0.05) PackageW = (float)(unchecked(e - _lastEnergy) * _energyUnit / dt);
                        }
                        _lastEnergy = e;
                        _lastTicks = now;
                    }

                    if (cpuLoad >= 90 && PackageW > 0) _fullLoadPower.Enqueue(PackageW); else _fullLoadPower.Clear();
                    while (_fullLoadPower.Count > ObserveSamples) _fullLoadPower.Dequeue();
                    float? cap = DetectObservedCap(_fullLoadPower, Limits.Pl1W, TempC, TjMax);
                    if (cap != null) ObservedCapW = cap;
                    else if (_fullLoadPower.Count >= ObserveSamples) ObservedCapW = null; // full load reached the limit: no hidden cap

                    Reasons.Clear();
                    if (_msr.ReadMsr(MSR_CORE_PERF_LIMIT_REASONS, out ulong reasons)) Reasons.AddRange(DecodeReasons(reasons));
                    HasValues = Limits.Pl1W > 0;
                }
                catch
                {
                    HasValues = false;
                }
            }
        }

        public void Close()
        {
            try { _msr?.Close(); } catch { }
            try { _mchbar?.Close(); } catch { }
            _msr = null;
            _mchbar = null;
        }

        public void Dispose() => Close();
    }
}
