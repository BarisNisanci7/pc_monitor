# Read-only: times different ways of invoking the EC read method to find the fast one.
$ErrorActionPreference = 'Stop'
$out = Join-Path $PSScriptRoot 'ec-timing.txt'
$lines = New-Object System.Collections.Generic.List[string]
function Log($s) { $lines.Add([string]$s); [IO.File]::WriteAllLines($out, $lines, (New-Object Text.UTF8Encoding $false)) }

Add-Type -ReferencedAssemblies System.Management -TypeDefinition @"
using System; using System.Management; using System.Diagnostics; using System.Collections.Generic;
public static class EcTime {
  static ManagementObject Obj() {
    using (var s = new ManagementObjectSearcher(@"root\WMI", "SELECT * FROM AcpiTest_MULong"))
      foreach (ManagementObject o in s.Get()) return o;
    return null;
  }
  const ulong ReadCpu = 0x043EUL | (1UL << 40);
  public static string Run() {
    var log = new List<string>();
    var obj = Obj();
    int n = 20;
    // A: fresh parameter object per call (what the bridge does now)
    var sw = Stopwatch.StartNew(); uint last = 0;
    for (int i = 0; i < n; i++) using (var a = obj.GetMethodParameters("GetSetULong")) { a["Data"] = ReadCpu; using (var r = obj.InvokeMethod("GetSetULong", a, null)) last = Convert.ToUInt32(r["Return"]); }
    log.Add("A fresh params:        " + (sw.ElapsedMilliseconds / (double)n).ToString("0.0") + " ms/call  last=0x" + last.ToString("x"));
    // B: object[] overload
    sw.Restart();
    try { for (int i = 0; i < n; i++) { object[] args = { ReadCpu, null }; obj.InvokeMethod("GetSetULong", args); last = Convert.ToUInt32(args[1]); }
      log.Add("B object[] overload:   " + (sw.ElapsedMilliseconds / (double)n).ToString("0.0") + " ms/call  last=0x" + last.ToString("x")); }
    catch (Exception e) { log.Add("B failed: " + e.Message); }
    // C: params fetched once from the CLASS, cloned per call
    sw.Restart();
    try { ManagementBaseObject tmpl; using (var cls = new ManagementClass(@"root\WMI", "AcpiTest_MULong", null)) tmpl = cls.GetMethodParameters("GetSetULong");
      for (int i = 0; i < n; i++) using (var a = (ManagementBaseObject)tmpl.Clone()) { a["Data"] = ReadCpu; using (var r = obj.InvokeMethod("GetSetULong", a, null)) last = Convert.ToUInt32(r["Return"]); }
      log.Add("C cloned template:     " + (sw.ElapsedMilliseconds / (double)n).ToString("0.0") + " ms/call  last=0x" + last.ToString("x")); }
    catch (Exception e) { log.Add("C failed: " + e.Message); }
    // D: one parameter object reused (the variant that broke)
    sw.Restart();
    try { using (var a = obj.GetMethodParameters("GetSetULong")) { var seen = new List<string>();
        for (int i = 0; i < n; i++) { a["Data"] = ReadCpu; using (var r = obj.InvokeMethod("GetSetULong", a, null)) { last = Convert.ToUInt32(r["Return"]); if (i < 4) seen.Add("0x" + last.ToString("x")); } }
        log.Add("D reused params:       " + (sw.ElapsedMilliseconds / (double)n).ToString("0.0") + " ms/call  first=" + string.Join(",", seen)); } }
    catch (Exception e) { log.Add("D failed: " + e.Message); }
    // E: reused params, different register each call (does the address stick?)
    try { using (var a = obj.GetMethodParameters("GetSetULong")) { var seen = new List<string>();
        foreach (ulong addr in new ulong[] { 0x043E, 0x0464, 0x075B, 0x078E }) { a["Data"] = addr | (1UL << 40); using (var r = obj.InvokeMethod("GetSetULong", a, null)) seen.Add(addr.ToString("x4") + "=0x" + Convert.ToUInt32(r["Return"]).ToString("x")); }
        log.Add("E reused, 4 addrs:     " + string.Join(" ", seen)); } }
    catch (Exception e) { log.Add("E failed: " + e.Message); }
    // F: InvokeMethodOptions with a timeout / no context, fresh params
    sw.Restart();
    try { var path = obj.Path; var scope = new ManagementScope(@"\\.\root\WMI"); scope.Connect();
      using (var o2 = new ManagementObject(scope, path, null)) { o2.Get();
        for (int i = 0; i < n; i++) using (var a = o2.GetMethodParameters("GetSetULong")) { a["Data"] = ReadCpu; using (var r = o2.InvokeMethod("GetSetULong", a, null)) last = Convert.ToUInt32(r["Return"]); } }
      log.Add("F explicit scope:      " + (sw.ElapsedMilliseconds / (double)n).ToString("0.0") + " ms/call  last=0x" + last.ToString("x")); }
    catch (Exception e) { log.Add("F failed: " + e.Message); }
    return string.Join("\n", log);
  }
}
"@
Log "time: $(Get-Date -Format o)"
try { Log ([EcTime]::Run()) } catch { Log "ERROR: $($_.Exception.Message)" }

# G: the CIM (MI) API PowerShell uses
try {
    $obj = Get-CimInstance -Namespace root/wmi -ClassName AcpiTest_MULong | Select-Object -First 1
    $data = [uint64]0x043E -bor ([uint64]1 -shl 40)
    $sw = [Diagnostics.Stopwatch]::StartNew()
    for ($i = 0; $i -lt 20; $i++) { $r = Invoke-CimMethod -InputObject $obj -MethodName GetSetULong -Arguments @{ Data = $data } }
    Log ("G Invoke-CimMethod:     {0:0.0} ms/call  last=0x{1:x}" -f ($sw.ElapsedMilliseconds / 20.0), [uint32]$r.Return)
    $session = New-CimSession
    $sw.Restart()
    for ($i = 0; $i -lt 20; $i++) { $r = Invoke-CimMethod -CimSession $session -InputObject $obj -MethodName GetSetULong -Arguments @{ Data = $data } }
    Log ("H CIM, one session:     {0:0.0} ms/call  last=0x{1:x}" -f ($sw.ElapsedMilliseconds / 20.0), [uint32]$r.Return)
} catch { Log "G/H ERROR: $($_.Exception.Message)" }
Log 'done'
