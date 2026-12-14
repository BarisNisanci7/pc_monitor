using System;
using System.Collections.Generic;
using System.Diagnostics;
using LibreHardwareMonitor.PawnIo;

namespace PcmBridge
{
    /// <summary>
    /// Intel package power limits (PL1 / PL2 with the PL1 time window), thermal limit and the
    /// reasons the CPU is currently held back, read from RAPL / thermal MSRs through PawnIO's
    /// IntelMSR module (every MSR used here is on its read allowlist). Read-only.
    /// Note: some laptops enforce lower limits through MMIO or the EC; those are not visible here,
    /// but the limit-reason bits still show when PL1 / PL2 is what is holding the CPU back.
    /// </summary>
    internal sealed class IntelPowerLimits : IDisposable
    {
        private const uint MSR_RAPL_POWER_UNIT = 0x606;
        private const uint MSR_PKG_POWER_LIMIT = 0x610;
        private const uint MSR_PKG_ENERGY_STATUS = 0x611;
        private const uint MSR_TEMPERATURE_TARGET = 0x1A2;
        private const uint IA32_PACKAGE_THERM_STATUS = 0x1B1;
        private const uint MSR_CORE_PERF_LIMIT_REASONS = 0x64F;

        public struct Decoded
        {
            public float Pl1W, Pl2W, Pl1WindowS;
            public bool Pl1Enabled, Pl2Enabled, Locked;
        }

        private readonly object _lock = new object();
        private IntelMsr _msr;
        private double _powerUnit, _energyUnit, _timeUnit;
        private uint _lastEnergy;
        private long _lastTicks;

        public bool Supported => _msr != null;
        public bool HasValues { get; private set; }
        public Decoded Limits;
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

        public void Update()
        {
            if (!Supported) return;
            lock (_lock)
            {
                try
                {
                    if (!_msr.ReadMsr(MSR_PKG_POWER_LIMIT, out ulong limit)) { HasValues = false; return; }
                    Limits = DecodeLimit(limit, _powerUnit, _timeUnit);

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
            _msr = null;
        }

        public void Dispose() => Close();
    }
}
