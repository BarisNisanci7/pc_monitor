# Short, self-restoring fan write test for Uniwill ECs.
# Backs up every register it touches, tries two ways of forcing ~70 % duty for a few
# seconds each, logs whether the writes stick and whether the fans react, then restores
# the original bytes (also on error).
$ErrorActionPreference = 'Stop'
$out = Join-Path $PSScriptRoot 'ec-write-test.txt'
$lines = New-Object System.Collections.Generic.List[string]
function Log($s) { $lines.Add($s); [IO.File]::WriteAllLines($out, $lines, (New-Object Text.UTF8Encoding $false)) }

$obj = Get-CimInstance -Namespace root/wmi -ClassName AcpiTest_MULong | Select-Object -First 1
function ReadEc([int]$addr) {
    $r = Invoke-CimMethod -InputObject $obj -MethodName GetSetULong -Arguments @{ Data = ([uint64]$addr -bor ([uint64]1 -shl 40)) }
    Start-Sleep -Milliseconds 6
    return ([uint32]$r.Return) -band 0xFF
}
function WriteEc([int]$addr, [int]$value, [string]$why = '') {
    $null = Invoke-CimMethod -InputObject $obj -MethodName GetSetULong -Arguments @{ Data = ([uint64]$addr -bor ([uint64]$value -shl 16)) }
    Start-Sleep -Milliseconds 6
    $back = ReadEc $addr
    if ($back -ne $value) { Log ("  write {0:x4}={1:x2} read back {2:x2}  <-- did not stick {3}" -f $addr, $value, $back, $why) }
    return $back
}
function Sample([string]$tag) {
    $r1 = (ReadEc 0x0464) * 256 + (ReadEc 0x0465); $r2 = (ReadEc 0x046C) * 256 + (ReadEc 0x046D)
    Log ("{0}: rpm1={1} rpm2={2} pwm1={3} pwm2={4} cpu={5} gpu={6} | 07c5={7:x2} 07c6={8:x2} 0f20={9:x2} 0f50={10:x2} 1804={11:x2} 1809={12:x2} 0751={13:x2}" -f $tag, $r1, $r2, (ReadEc 0x075B), (ReadEc 0x075C), (ReadEc 0x043E), (ReadEc 0x044F), (ReadEc 0x07C5), (ReadEc 0x07C6), (ReadEc 0x0F20), (ReadEc 0x0F50), (ReadEc 0x1804), (ReadEc 0x1809), (ReadEc 0x0751))
}

$duty = 140   # 70 % of 200
$regs = @(0x0741, 0x0751, 0x07C5, 0x07C6) + (0x0F00..0x0F5F)
$backup = @{}
Log "time: $(Get-Date -Format o)"
foreach ($a in $regs) { $backup[$a] = ReadEc $a }
Log ("backup: 0741={0:x2} 0751={1:x2} 07c5={2:x2} 07c6={3:x2}" -f $backup[0x0741], $backup[0x0751], $backup[0x07C5], $backup[0x07C6])
Sample 'before'

function Restore {
    Log 'restoring original registers'
    # Tables first, then the switches that select them.
    foreach ($a in (0x0F00..0x0F5F)) { $null = WriteEc $a $backup[$a] 'restore' }
    foreach ($a in @(0x07C5, 0x07C6, 0x0741, 0x0751)) { $null = WriteEc $a $backup[$a] 'restore' }
    $bad = @($regs | Where-Object { (ReadEc $_) -ne $backup[$_] })
    Log ("restore check: {0} of {1} registers differ {2}" -f $bad.Count, $regs.Count, (($bad | ForEach-Object { '{0:x4}' -f $_ }) -join ' '))
}

try {
    # ---- Method A: what PcmBridge does today (split tables + one flat zone per fan) ----
    Log '--- method A: split tables, single zone at 70 %'
    $null = WriteEc 0x07C5 ($backup[0x07C5] -bor 0x80) 'split bit'
    $null = WriteEc 0x0F00 115; $null = WriteEc 0x0F10 0; $null = WriteEc 0x0F20 $duty
    $null = WriteEc 0x0F30 120; $null = WriteEc 0x0F40 0; $null = WriteEc 0x0F50 $duty
    for ($i = 1; $i -le 15; $i++) {
        $null = WriteEc (0x0F00 + $i) (115 + $i + 1); $null = WriteEc (0x0F10 + $i) (115 + $i); $null = WriteEc (0x0F20 + $i) 200
        $null = WriteEc (0x0F30 + $i) (120 + $i + 1); $null = WriteEc (0x0F40 + $i) (120 + $i); $null = WriteEc (0x0F50 + $i) 200
    }
    $null = WriteEc 0x07C6 ($backup[0x07C6] -bor 0x04) 'enable tables'
    $null = WriteEc 0x1804 $duty 'direct pwm1'; $null = WriteEc 0x1809 $duty 'direct pwm2'
    1..5 | ForEach-Object { Start-Sleep -Milliseconds 1000; Sample "A$_" }

    # Back to the OEM state between the two methods.
    Restore
    Start-Sleep -Milliseconds 1500
    Sample 'between'

    # ---- Method B: keep the OEM table layout, only flatten the speed columns ----
    Log '--- method B: OEM layout kept, every speed entry = 70 %'
    foreach ($a in (0x0F20..0x0F2F)) { $null = WriteEc $a $duty }
    foreach ($a in (0x0F50..0x0F5F)) { $null = WriteEc $a $duty }
    1..5 | ForEach-Object { Start-Sleep -Milliseconds 1000; Sample "B$_" }
}
catch { Log "ERROR: $($_.Exception.Message)" }
finally {
    try { Restore } catch { Log "RESTORE ERROR: $($_.Exception.Message)" }
    Start-Sleep -Milliseconds 2000
    Sample 'after'
    Log 'done'
}
