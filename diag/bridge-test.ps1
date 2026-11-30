# Runs the real PcmBridge.exe elevated and talks to it the way the app does:
# poll, enable EC control, fans to 70 % for a few seconds, back to auto, one colour change
# (restored afterwards). Compares the EC fan tables before and after.
$ErrorActionPreference = 'Stop'
$out = Join-Path $PSScriptRoot 'bridge-test.txt'
$lines = New-Object System.Collections.Generic.List[string]
function Log($s) { $lines.Add([string]$s); [IO.File]::WriteAllLines($out, $lines, (New-Object Text.UTF8Encoding $false)) }

$obj = Get-CimInstance -Namespace root/wmi -ClassName AcpiTest_MULong | Select-Object -First 1
function ReadEc([int]$addr) {
    $r = Invoke-CimMethod -InputObject $obj -MethodName GetSetULong -Arguments @{ Data = ([uint64]$addr -bor ([uint64]1 -shl 40)) }
    Start-Sleep -Milliseconds 6
    return ([uint32]$r.Return) -band 0xFF
}
function Snapshot { $h = @{}; foreach ($a in (@(0x0741, 0x0751, 0x07C5, 0x07C6) + (0x0F00..0x0F5F))) { $h[$a] = ReadEc $a }; return $h }

$exe = Join-Path (Split-Path $PSScriptRoot) 'src-tauri\resources\bridge\PcmBridge.exe'
Log "time: $(Get-Date -Format o)  exe: $((Get-Item $exe).LastWriteTime)"
$before = Snapshot

$listener = New-Object Net.Sockets.TcpListener ([Net.IPAddress]::Loopback, 0)
$listener.Start()
$port = $listener.LocalEndpoint.Port
$proc = Start-Process $exe -ArgumentList "--connect $port --token diag --parent $PID" -PassThru -WindowStyle Hidden
$client = $null
try {
    $task = $listener.AcceptTcpClientAsync()
    if (-not $task.Wait(30000)) { throw 'bridge did not connect' }
    $client = $task.Result
    $stream = $client.GetStream(); $stream.ReadTimeout = 60000
    $reader = New-Object IO.StreamReader($stream, (New-Object Text.UTF8Encoding $false))
    $writer = New-Object IO.StreamWriter($stream, (New-Object Text.UTF8Encoding $false)); $writer.NewLine = "`n"; $writer.AutoFlush = $true
    Log "hello: $($reader.ReadLine())"

    function Send([string]$cmd) {
        $sw = [Diagnostics.Stopwatch]::StartNew()
        $writer.WriteLine($cmd); $line = $reader.ReadLine()
        return @{ ms = $sw.ElapsedMilliseconds; line = $line }
    }
    function Poll([string]$tag) {
        $r = Send 'poll'; $j = $r.line | ConvertFrom-Json
        $ec = ($j.sensors | Where-Object { $_.id -like 'ec/*' } | ForEach-Object { "$($_.id)=$($_.value)" }) -join ' '
        $ctl = ($j.controls | ForEach-Object { "$($_.id):$($_.mode):$($_.percent)%/$($_.rpm)rpm" }) -join ' '
        Log ("{0} [{1} ms] sensors={2} ec={3} enabled={4} boost={5} msg='{6}'" -f $tag, $r.ms, $j.sensors.Count, $j.ecBackend, $j.ecEnabled, $j.fanBoost, $j.message)
        Log "    ec: $ec"
        Log "    controls: $ctl"
        Log "    rgb: $($j.rgb | ConvertTo-Json -Compress)"
        return $j
    }
    function Cmd([string]$c) { $r = Send $c; Log ("cmd '{0}' [{1} ms] -> {2}" -f $c, $r.ms, $r.line) }

    $j = Poll 'poll1'
    Start-Sleep -Milliseconds 1000
    $j = Poll 'poll2'
    Cmd 'ec on'
    1..9 | ForEach-Object { Start-Sleep -Milliseconds 3000; $j = Poll "prep$_" }
    Cmd 'set ec/fan1 70'
    Cmd 'set ec/fan2 70'
    1..4 | ForEach-Object { Start-Sleep -Milliseconds 1000; $null = Poll "manual$_" }
    Cmd 'set ec/fan1 45'
    Cmd 'set ec/fan2 45'
    1..3 | ForEach-Object { Start-Sleep -Milliseconds 1000; $null = Poll "lower$_" }
    Cmd 'auto ec/fan1'
    1..2 | ForEach-Object { Start-Sleep -Milliseconds 1200; $j = Poll "auto$_" }

    if ($j.rgb -and $j.rgb.supported) {
        $o = $j.rgb
        Cmd "rgb 0 200 255 $($o.brightness) 0"
        Start-Sleep -Milliseconds 1500
        Cmd "rgb 255 60 0 $($o.brightness) 0"
        Start-Sleep -Milliseconds 1500
        Cmd ("rgb {0} {1} {2} {3} {4}" -f $o.r, $o.g, $o.b, $o.brightness, [int][bool]$o.rainbow)
    }
    Cmd 'boost off'
    $writer.WriteLine('quit')
}
catch { Log "ERROR: $($_.Exception.Message)" }
finally {
    if ($client) { $client.Close() }
    $listener.Stop()
    if (-not $proc.WaitForExit(15000)) { Log 'bridge did not exit, killing'; $proc.Kill() }
    Start-Sleep -Milliseconds 500
    $after = Snapshot
    $diff = @($before.Keys | Where-Object { $before[$_] -ne $after[$_] } | Sort-Object)
    Log ("ec state after exit: {0} of {1} registers differ {2}" -f $diff.Count, $before.Count, (($diff | ForEach-Object { '{0:x4}:{1:x2}->{2:x2}' -f $_, $before[$_], $after[$_] }) -join ' '))
    Log 'done'
}
