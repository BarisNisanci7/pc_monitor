using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.InteropServices;

namespace PcmBridge
{
    /// <summary>
    /// Blocks outgoing connections of given programs with Windows Filtering Platform filters held in
    /// a *dynamic* session: Windows itself deletes them when the session closes, and it closes the
    /// session when this process ends for any reason (crash, kill, power loss). Nothing is written to
    /// the firewall's stored rules. Loopback stays open, as with a normal firewall rule.
    /// </summary>
    internal sealed class NetBlock : IDisposable
    {
        private IntPtr _engine;

        /// <summary>Opens a session that blocks every path given (all or nothing). Needs elevation.</summary>
        public NetBlock(IEnumerable<string> paths)
        {
            IntPtr name = Marshal.StringToHGlobalUni("PC Monitor");
            try
            {
                var display = new DisplayData { name = name };
                var session = new Session { display = display, flags = 1 /* FWPM_SESSION_FLAG_DYNAMIC */ };
                Check(FwpmEngineOpen0(null, 10 /* RPC_C_AUTHN_WINNT */, IntPtr.Zero, ref session, out _engine));
                var sub = new SubLayer { key = Guid.NewGuid(), display = display, weight = 0x7000 };
                Check(FwpmSubLayerAdd0(_engine, ref sub, IntPtr.Zero));
                foreach (string path in paths)
                {
                    Add(path, LayerConnectV4, sub.key, display);
                    Add(path, LayerConnectV6, sub.key, display);
                }
            }
            catch
            {
                Dispose();
                throw;
            }
            finally
            {
                Marshal.FreeHGlobal(name);
            }
        }

        private void Add(string path, Guid layer, Guid subLayer, DisplayData display)
        {
            Check(FwpmGetAppIdFromFileName0(path, out IntPtr appId));
            int size = Marshal.SizeOf(typeof(Condition));
            IntPtr conditions = Marshal.AllocHGlobal(size * 2);
            try
            {
                Marshal.StructureToPtr(new Condition { field = ConditionAppId, match = 0 /* EQUAL */, value = new Value { type = 12 /* BYTE_BLOB */, data = appId } }, conditions, false);
                Marshal.StructureToPtr(new Condition { field = ConditionFlags, match = 8 /* FLAGS_NONE_SET */, value = new Value { type = 3 /* UINT32 */, data = (IntPtr)1 /* IS_LOOPBACK */ } }, conditions + size, false);
                var filter = new Filter
                {
                    display = display,
                    layer = layer,
                    subLayer = subLayer,
                    conditionCount = 2,
                    conditions = conditions,
                    action = new FilterAction { type = 0x1001 /* FWP_ACTION_BLOCK */ },
                };
                Check(FwpmFilterAdd0(_engine, ref filter, IntPtr.Zero, out _));
            }
            finally
            {
                Marshal.FreeHGlobal(conditions);
                FwpmFreeMemory0(ref appId);
            }
        }

        public void Dispose()
        {
            if (_engine == IntPtr.Zero) return;
            FwpmEngineClose0(_engine);
            _engine = IntPtr.Zero;
        }

        private static void Check(uint code)
        {
            if (code != 0) throw new InvalidOperationException(new Win32Exception((int)code).Message + " (0x" + code.ToString("X") + ")");
        }

        private static readonly Guid LayerConnectV4 = new Guid("c38d57d1-05a7-4c33-904f-7fbceee60e82");
        private static readonly Guid LayerConnectV6 = new Guid("4a72393b-319f-44bc-84c3-ba54dcb3b6b4");
        private static readonly Guid ConditionAppId = new Guid("d78e1e87-8644-4ea5-9437-d809ecefc971");
        private static readonly Guid ConditionFlags = new Guid("632ce23b-5167-435c-86d7-e903684aa80c");

        // fwpmtypes.h / fwptypes.h, x64 (the bridge is x64 only).
        [StructLayout(LayoutKind.Sequential)]
        private struct DisplayData { public IntPtr name, description; }

        [StructLayout(LayoutKind.Sequential)]
        private struct Blob { public uint size; public IntPtr data; }

        [StructLayout(LayoutKind.Sequential)]
        private struct Value { public int type; public IntPtr data; }

        [StructLayout(LayoutKind.Sequential)]
        private struct FilterAction { public uint type; public Guid key; }

        [StructLayout(LayoutKind.Sequential)]
        private struct Condition { public Guid field; public int match; public Value value; }

        [StructLayout(LayoutKind.Sequential)]
        private struct Session
        {
            public Guid key;
            public DisplayData display;
            public uint flags, txnWaitMs, processId;
            public IntPtr sid, username;
            public int kernelMode;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct SubLayer
        {
            public Guid key;
            public DisplayData display;
            public uint flags;
            public IntPtr providerKey;
            public Blob providerData;
            public ushort weight;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct Filter
        {
            public Guid key;
            public DisplayData display;
            public uint flags;
            public IntPtr providerKey;
            public Blob providerData;
            public Guid layer, subLayer;
            public Value weight;
            public uint conditionCount;
            public IntPtr conditions;
            public FilterAction action;
            public ulong context0, context1;
            public IntPtr reserved;
            public ulong id;
            public Value effectiveWeight;
        }

        [DllImport("fwpuclnt.dll", CharSet = CharSet.Unicode)]
        private static extern uint FwpmEngineOpen0(string server, uint authn, IntPtr identity, ref Session session, out IntPtr engine);

        [DllImport("fwpuclnt.dll")]
        private static extern uint FwpmEngineClose0(IntPtr engine);

        [DllImport("fwpuclnt.dll")]
        private static extern uint FwpmSubLayerAdd0(IntPtr engine, ref SubLayer subLayer, IntPtr sd);

        [DllImport("fwpuclnt.dll")]
        private static extern uint FwpmFilterAdd0(IntPtr engine, ref Filter filter, IntPtr sd, out ulong id);

        [DllImport("fwpuclnt.dll", CharSet = CharSet.Unicode)]
        private static extern uint FwpmGetAppIdFromFileName0(string file, out IntPtr appId);

        [DllImport("fwpuclnt.dll")]
        private static extern void FwpmFreeMemory0(ref IntPtr p);
    }
}
