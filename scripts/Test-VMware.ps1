param([string]$Iso, [string]$Firmware, [int]$TimeoutSeconds, [switch]$Enable3D, [switch]$Gui)
. "$PSScriptRoot/Gyos.ps1"

function Read-SerialUntil([hashtable]$Channel, [regex]$Pattern) {
    while ($true) {
        $match = $Pattern.Match($Channel.Pending)
        if ($match.Success) {
            $Channel.Pending = $Channel.Pending.Substring($match.Index + $match.Length)
            return $match
        }
        $remaining = $Channel.Deadline - [DateTime]::UtcNow
        if ($remaining.TotalMilliseconds -le 0) { throw "Timed out waiting for serial output matching $Pattern." }
        $read = $Channel.Pipe.ReadAsync($Channel.Buffer, 0, $Channel.Buffer.Length)
        if (!$read.Wait($remaining)) { throw "Timed out waiting for serial output matching $Pattern." }
        $count = $read.GetAwaiter().GetResult()
        if ($count -eq 0) { throw 'VMware closed the serial connection.' }
        $Channel.Log.Write($Channel.Buffer, 0, $count)
        $Channel.Pending += [Text.Encoding]::ASCII.GetString($Channel.Buffer, 0, $count)
    }
}

$tools = Get-GyosVMware
if (!$tools.vmrun) { throw 'The VMware test requires vmrun.exe.' }
$token = [guid]::NewGuid().ToString('N')
$name = "gyos-$token"
$directory = Join-Path $script:Project ".artifacts/tests/vmware-$token"
[void][IO.Directory]::CreateDirectory($directory)
$vmx = Join-Path $directory 'gyos.vmx'
$serial = Join-Path $directory 'serial.log'
$before = (Get-FileHash -LiteralPath $Iso).Hash.ToLowerInvariant()
$report = [ordered]@{
    iso = Split-Path -Leaf $Iso
    sha256 = $before
    hypervisor = 'VMware Workstation'
    version = [Diagnostics.FileVersionInfo]::GetVersionInfo($tools.vmrun).ProductVersion
    firmware = $Firmware.ToLowerInvariant()
    enable3d = [bool]$Enable3D
    result = 'fail'
    error = $null
}

$pipe = $null
$log = $null
try {
    Start-GyosVMware $tools $Iso $Firmware -Headless:(!$Gui) -Directory $directory -SerialPipe $name -Enable3D:$Enable3D
    $pipe = [IO.Pipes.NamedPipeClientStream]::new('.', $name, [IO.Pipes.PipeDirection]::InOut,
        [IO.Pipes.PipeOptions]::Asynchronous)
    $pipe.Connect(30000)
    $log = [IO.File]::Open($serial, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Read)
    $channel = @{
        Pipe = $pipe; Log = $log; Buffer = [byte[]]::new(8192); Pending = ''
        Deadline = [DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
    }
    $null = Read-SerialUntil $channel 'gyos@gyos:[^\r\n]*\$ '
    $probePath = Join-Path $script:Project 'tests/guest/graphics.sh'
    $scriptBytes = [IO.File]::ReadAllBytes($probePath)
    $compressed = [IO.MemoryStream]::new()
    $gzip = [IO.Compression.GZipStream]::new($compressed, [IO.Compression.CompressionLevel]::Optimal, $true)
    try { $gzip.Write($scriptBytes, 0, $scriptBytes.Length) }
    finally { $gzip.Dispose() }
    try { $probe = [Convert]::ToBase64String($compressed.ToArray()) }
    finally { $compressed.Dispose() }
    $command = @'
( for n in $(seq 1 60); do if systemctl -q is-active graphical.target && systemctl --user show-environment | grep -q '^WAYLAND_DISPLAY=' && pgrep -u "$(id -u)" -x xfce4-terminal >/dev/null; then break; fi; sleep 1; done; printf %s PROBE | base64 -d | gzip -dc | timeout 240 systemd-run --user --pipe --wait --collect /bin/sh -s ); printf '\nGYOS:%s:%s\n' TOKEN "$?"
'@
    $bytes = [Text.Encoding]::ASCII.GetBytes($command.Replace('PROBE', $probe).Replace('TOKEN', $token) + "`n")
    $pipe.Write($bytes, 0, $bytes.Length)
    $completion = Read-SerialUntil $channel "\r?\nGYOS:${token}:(\d+)\r?\n"
    if ($completion.Groups[1].Value -ne '0') {
        try {
            $diagTok = [guid]::NewGuid().ToString('N')
            $diagCmd = 'systemd-run --user --pipe --wait --collect /bin/sh -c "cat \"\$XDG_RUNTIME_DIR/gyos-labwc.log\" 2>/dev/null || true; echo ---GL---; timeout 4 env GDK_BACKEND=wayland GSK_RENDERER=gl gyos-shell 2>&1 || true; echo ---CAIRO---; timeout 4 env GDK_BACKEND=wayland GSK_RENDERER=cairo GDK_DISABLE=vulkan gyos-shell 2>&1 || true"; printf "\nDIAG:%s\n" ' + $diagTok + "`n"
            $dBytes = [Text.Encoding]::ASCII.GetBytes($diagCmd)
            $pipe.Write($dBytes, 0, $dBytes.Length)
            $null = Read-SerialUntil $channel ("DIAG:$diagTok")
        } catch {}
        $log.Dispose()
        $log = $null
        throw "The guest graphics check failed. See $serial."
    }
    $log.Dispose()
    $log = $null
    $frame = [regex]::Match([IO.File]::ReadAllText($serial),
        '\r?\nGYOS_FRAME_BEGIN\r?\n([A-Za-z0-9+/=\r\n]+)GYOS_FRAME_END')
    if (!$frame.Success) { throw 'The guest did not return a Wayland capture.' }
    $png = [Convert]::FromBase64String($frame.Groups[1].Value)
    if ($png.Length -le 24 -or [BitConverter]::ToString($png, 0, 8) -ne '89-50-4E-47-0D-0A-1A-0A') {
        throw 'The Wayland capture is not a valid PNG file.'
    }
    [IO.File]::WriteAllBytes((Join-Path $directory 'wayland.png'), $png)
    $notifications = [regex]::Match([IO.File]::ReadAllText($serial),
        'GYOS_NOTIFICATIONS_BEGIN\r?\n([A-Za-z0-9+/=\r\n]+)GYOS_NOTIFICATIONS_END')
    if ($notifications.Success) {
        [IO.File]::WriteAllBytes((Join-Path $directory 'notifications.png'),
            [Convert]::FromBase64String($notifications.Groups[1].Value))
    }
    $installer = [regex]::Match([IO.File]::ReadAllText($serial),
        'GYOS_INSTALLER_BEGIN\r?\n([A-Za-z0-9+/=\r\n]+)GYOS_INSTALLER_END')
    if ($installer.Success) {
        [IO.File]::WriteAllBytes((Join-Path $directory 'installer.png'),
            [Convert]::FromBase64String($installer.Groups[1].Value))
    }
    $software = [regex]::Match([IO.File]::ReadAllText($serial),
        'GYOS_SOFTWARE_BEGIN\r?\n([A-Za-z0-9+/=\r\n]+)GYOS_SOFTWARE_END')
    if ($software.Success) {
        [IO.File]::WriteAllBytes((Join-Path $directory 'software.png'),
            [Convert]::FromBase64String($software.Groups[1].Value))
    }
    $updates = [regex]::Match([IO.File]::ReadAllText($serial),
        'GYOS_UPDATES_BEGIN\r?\n([A-Za-z0-9+/=\r\n]+)GYOS_UPDATES_END')
    if ($updates.Success) {
        [IO.File]::WriteAllBytes((Join-Path $directory 'updates.png'),
            [Convert]::FromBase64String($updates.Groups[1].Value))
    }
    $monitor = [regex]::Match([IO.File]::ReadAllText($serial),
        'GYOS_MONITOR_BEGIN\r?\n([A-Za-z0-9+/=\r\n]+)GYOS_MONITOR_END')
    if ($monitor.Success) {
        [IO.File]::WriteAllBytes((Join-Path $directory 'monitor.png'),
            [Convert]::FromBase64String($monitor.Groups[1].Value))
    }
    $greeterPreview = [regex]::Match([IO.File]::ReadAllText($serial),
        'GYOS_GREETER_PREVIEW_BEGIN\r?\n([A-Za-z0-9+/=\r\n]+)GYOS_GREETER_PREVIEW_END')
    if ($greeterPreview.Success) {
        [IO.File]::WriteAllBytes((Join-Path $directory 'greeter-preview.png'),
            [Convert]::FromBase64String($greeterPreview.Groups[1].Value))
    }
    if ((Get-FileHash -LiteralPath $Iso).Hash.ToLowerInvariant() -ne $before) {
        throw 'The ISO changed during the test.'
    }
    $report.result = 'pass'
    Write-Host "VMware $Firmware passed the labwc, native Wayland, Mesa EGL, and XWayland GLX checks."
} catch {
    $report.error = $_.Exception.Message
    throw
} finally {
    if ($log) { $log.Dispose() }
    if ($pipe) { $pipe.Dispose() }
    $report.finished_utc = [DateTime]::UtcNow.ToString('o')
    $report | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $directory 'result.json') -Encoding utf8
    Write-Host "VMware test report $directory"
    if ((& $tools.vmrun -T ws list) -contains $vmx) {
        & $tools.vmrun -T ws stop $vmx hard
        if ($LASTEXITCODE -ne 0) { Write-Warning "VMware could not power off the test guest $vmx." }
    }
}
