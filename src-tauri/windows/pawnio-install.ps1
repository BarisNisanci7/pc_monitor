# Run by the PC Monitor installer (hooks.nsh) when the user agrees to install PawnIO.
# PawnIO's setup is not redistributed with PC Monitor: it is downloaded from the official
# release, checked against a pinned SHA256 and run silently (it asks for UAC itself).
# Exit codes: setup's own (0 ok, 3010 ok + restart, 183 already installed), 10 download failed, 11 hash mismatch,
# 12 UAC declined / could not start.
param([Parameter(Mandatory = $true)][string]$Dir)

$ErrorActionPreference = 'Stop'
$url = 'https://github.com/namazso/PawnIO.Setup/releases/download/2.2.0/PawnIO_setup.exe'
$sha256 = '1F519A22E47187F70A1379A48CA604981C4FCF694F4E65B734AAA74A9FBA3032'
$file = Join-Path $Dir 'PawnIO_setup.exe'

try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -Uri $url -OutFile $file -UseBasicParsing
} catch {
    Write-Output "PawnIO could not be downloaded: $($_.Exception.Message)"
    exit 10
}

if ((Get-FileHash -Path $file -Algorithm SHA256).Hash -ne $sha256) {
    Remove-Item $file -Force -ErrorAction SilentlyContinue
    Write-Output 'The PawnIO setup file does not match the expected checksum; it was not installed.'
    exit 11
}

try {
    $p = Start-Process -FilePath $file -ArgumentList '-install', '-silent' -Verb RunAs -Wait -PassThru
} catch {
    Write-Output "PawnIO setup could not be started: $($_.Exception.Message)"
    exit 12
}
exit $p.ExitCode
