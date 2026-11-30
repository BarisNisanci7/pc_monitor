# Read-only diagnostic: dumps fan-related Uniwill EC registers and the app's settings.
# Performs EC *reads* only (function flag 1); nothing is written to the EC.
$ErrorActionPreference = 'Continue'
$out = Join-Path $PSScriptRoot 'ec-dump.txt'
$lines = New-Object System.Collections.Generic.List[string]
function Log($s) { $lines.Add($s) }

Log "time: $(Get-Date -Format o)"
Log "admin: $(([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator))"

try {
    $obj = Get-CimInstance -Namespace root/wmi -ClassName AcpiTest_MULong -ErrorAction Stop | Select-Object -First 1
    Log "wmi instance: $($obj.InstanceName)"
} catch { Log "wmi error: $($_.Exception.Message)"; $obj = $null }

function ReadEc([int]$addr) {
    $data = [uint64]$addr -bor ([uint64]1 -shl 40)
    $r = Invoke-CimMethod -InputObject $obj -MethodName GetSetULong -Arguments @{ Data = $data } -ErrorAction Stop
    Start-Sleep -Milliseconds 6
    return [uint32]$r.Return
}

if ($obj) {
    $named = [ordered]@{
        'barebone_id 0740' = 0x0740; 'ap_oem 0741' = 0x0741; 'support5 0742' = 0x0742
        'custom_profile 0727' = 0x0727; 'fan_mode 0751' = 0x0751
        'features0 0765' = 0x0765; 'features1 0766' = 0x0766; 'kb_mode 0767' = 0x0767; 'kb_status 078c' = 0x078C
        'caps 078e' = 0x078E; 'split_tables 07c5' = 0x07C5; 'enable_tables 07c6' = 0x07C6
        'cpu_temp 043e' = 0x043E; 'gpu_temp 044f' = 0x044F
        'fan1_rpm_hi 0464' = 0x0464; 'fan1_rpm_lo 0465' = 0x0465; 'fan2_rpm_hi 046c' = 0x046C; 'fan2_rpm_lo 046d' = 0x046D
        'pwm1 075b' = 0x075B; 'pwm2 075c' = 0x075C; 'pwm1_w 1804' = 0x1804; 'pwm2_w 1809' = 0x1809
    }
    foreach ($k in $named.Keys) {
        try { $v = ReadEc $named[$k]; Log ("{0,-22} raw=0x{1:x8} byte=0x{2:x2} ({2})" -f $k, $v, ($v -band 0xFF)) }
        catch { Log ("{0,-22} ERROR {1}" -f $k, $_.Exception.Message) }
    }
    foreach ($range in @(@(0x0743, 0x0747), @(0x0786, 0x078A), @(0x0F00, 0x0F5F))) {
        $row = ''
        for ($a = $range[0]; $a -le $range[1]; $a++) {
            if ((($a - $range[0]) % 16) -eq 0) { if ($row) { Log $row }; $row = ('{0:x4}:' -f $a) }
            try { $row += (' {0:x2}' -f ((ReadEc $a) -band 0xFF)) } catch { $row += ' ??' }
        }
        Log $row
    }
    # Three samples a second apart: do the fans / duties move?
    for ($i = 0; $i -lt 3; $i++) {
        Start-Sleep -Milliseconds 900
        try {
            $r1 = ((ReadEc 0x0464) -band 0xFF) * 256 + ((ReadEc 0x0465) -band 0xFF)
            $r2 = ((ReadEc 0x046C) -band 0xFF) * 256 + ((ReadEc 0x046D) -band 0xFF)
            Log ("sample{0}: rpm1={1} rpm2={2} pwm1={3} pwm2={4} cpu={5} gpu={6} mode=0x{7:x2}" -f $i, $r1, $r2, ((ReadEc 0x075B) -band 0xFF), ((ReadEc 0x075C) -band 0xFF), ((ReadEc 0x043E) -band 0xFF), ((ReadEc 0x044F) -band 0xFF), ((ReadEc 0x0751) -band 0xFF))
        } catch { Log "sample$i ERROR $($_.Exception.Message)" }
    }
}

Log '--- processes'
Get-Process pc-monitor, PcmBridge, GCUBridge, GamingCenter3_Cross -ErrorAction SilentlyContinue | ForEach-Object { Log ("{0} pid={1} start={2} path={3}" -f $_.Name, $_.Id, $_.StartTime, $_.Path) }
Log '--- app data'
$data = Join-Path $env:APPDATA 'com.pcmonitor.app'
Log "dir: $data"
foreach ($f in 'settings.json', 'fan_curves.json') {
    $p = Join-Path $data $f
    if (Test-Path $p) { Log "== $f ($((Get-Item $p).LastWriteTime))"; Log (Get-Content $p -Raw) } else { Log "== $f missing" }
}
Log '--- pawnio'
Log ("installed: " + [bool](Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -match 'PawnIO' }))

[IO.File]::WriteAllLines($out, $lines, (New-Object Text.UTF8Encoding $false))
