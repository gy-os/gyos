$ErrorActionPreference = 'Stop'
$script:Project = Split-Path -Parent $PSScriptRoot
$script:Distro = if ($env:GYOS_WSL_DISTRO) { $env:GYOS_WSL_DISTRO } else { 'Debian' }

function Invoke-GyosWsl {
    param([Parameter(Mandatory)][string[]]$Command, [switch]$Root)
    $arguments = @('--distribution', $script:Distro)
    if ($Root) { $arguments += @('--user', 'root') }
    & wsl.exe @arguments --exec @Command
    if ($LASTEXITCODE -ne 0) { throw "WSL ($script:Distro) returned exit code $LASTEXITCODE for $($Command[0])." }
}

function Convert-GyosPath([string]$Path) {
    $fullPath = [IO.Path]::GetFullPath($Path)
    (Invoke-GyosWsl @('wslpath', '-a', $fullPath)).Trim()
}

function Get-GyosPaths {
    $projectWsl = Convert-GyosPath $script:Project
    $linuxHome = (Invoke-GyosWsl @('printenv', 'HOME')).Trim()
    if (!$linuxHome.StartsWith('/')) { throw 'WSL did not report an absolute home directory.' }
    @{ Project = $projectWsl; Cache = "$linuxHome/.cache/gyos" }
}

function Invoke-GyosBuildTask([string]$Task, [switch]$WslRoot) {
    $paths = Get-GyosPaths
    if ($Task -eq 'build-iso') {
        Invoke-GyosWsl @('mkdir', '-p', '--', $paths.Cache)
    }
    $namespace = @('unshare', '--mount', '--propagation', 'private', '--')
    $command = $namespace + @('bash', "$($paths.Project)/scripts/linux/$Task.sh", $paths.Project, $paths.Cache)
    if (!$WslRoot) { $command = @('sudo', '--') + $command }
    Invoke-GyosWsl $command -Root:$WslRoot
}

function Get-GyosIso([string]$Iso) {
    if ($Iso) {
        $file = Get-Item -LiteralPath $Iso -ErrorAction Stop
        if ($file -isnot [IO.FileInfo] -or $file.Extension -ne '.iso') {
            throw 'The VM requires an ISO file.'
        }
        return $file.FullName
    }
    $releaseRoot = Join-Path $script:Project 'releases'
    $candidate = Get-ChildItem -LiteralPath $releaseRoot -Recurse -File -Filter 'gyos-*-amd64.iso' -ErrorAction SilentlyContinue |
        Where-Object { $_.Directory.Name -cmatch '^[0-9a-f]{64}$' } |
        Sort-Object LastWriteTimeUtc -Descending |
        Select-Object -First 1
    if (!$candidate) { throw 'No GYos ISO found. Run .\iso.ps1 first.' }
    $candidate.FullName
}

function Get-GyosVMware {
    $folders = @(
        (Get-ItemProperty 'HKLM:\SOFTWARE\VMware, Inc.\VMware Workstation' -ErrorAction SilentlyContinue).InstallPath
        (Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\VMware, Inc.\VMware Workstation' -ErrorAction SilentlyContinue).InstallPath
        foreach ($programFiles in @($env:ProgramFiles, ${env:ProgramFiles(x86)})) {
            if ($programFiles) { Join-Path $programFiles 'VMware\VMware Workstation' }
        }
    ) | Where-Object { $_ }
    $result = @{}
    foreach ($tool in @('vmware', 'vmrun', 'vmware-vdiskmanager')) {
        $command = Get-Command "$tool.exe" -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($command) { $result[$tool] = $command.Source; continue }
        foreach ($folder in $folders) {
            $candidate = Join-Path $folder "$tool.exe"
            if (Test-Path -LiteralPath $candidate -PathType Leaf) { $result[$tool] = $candidate; break }
        }
    }
    $result
}

function Start-GyosVMware {
    param([hashtable]$Tools, [string]$Iso, [string]$Firmware, [switch]$Headless, [int]$DiskGiB,
        [string]$Directory, [string]$SerialPipe, [switch]$Enable3D)
    if (!$Tools.vmrun -and !$Tools.vmware) { throw 'VMware Workstation was not found.' }
    if ($Headless -and !$Tools.vmrun) { throw 'Headless VMware launch requires vmrun.exe.' }
    if ($DiskGiB -and !$Tools['vmware-vdiskmanager']) { throw 'Creating a VMware disk requires vmware-vdiskmanager.exe.' }

    $folder = $Directory
    if (!$folder) {
        $hash = (Get-FileHash -LiteralPath $Iso).Hash.ToLowerInvariant()
        $folder = Join-Path $script:Project ".artifacts\vmware\$hash-${Firmware}-${DiskGiB}GiB"
    }
    [void][IO.Directory]::CreateDirectory($folder)
    $vmx = Join-Path $folder 'gyos.vmx'
    if (Get-ChildItem -LiteralPath $folder -Filter '*.lck') { throw "VMware has locked $folder." }
    $vmFirmware = if ($Firmware -eq 'UEFI') { 'efi' } else { 'bios' }
    $settings = @(
        '.encoding = "UTF-8"'
        'config.version = "8"'
        'virtualHW.version = "19"'
        'displayName = "GYos Live"'
        'guestOS = "debian12-64"'
        "firmware = `"$vmFirmware`""
        'memsize = "2048"'
        'numvcpus = "2"'
        'bios.bootOrder = "cdrom,hdd"'
        'pciBridge0.present = "TRUE"'
        'pciBridge4.present = "TRUE"'
        'pciBridge4.virtualDev = "pcieRootPort"'
        'pciBridge4.functions = "8"'
        'sata0.present = "TRUE"'
        'sata0:0.present = "TRUE"'
        'sata0:0.deviceType = "cdrom-image"'
        "sata0:0.fileName = `"$Iso`""
        'ethernet0.present = "TRUE"'
        'ethernet0.connectionType = "nat"'
        'ethernet0.virtualDev = "e1000e"'
        'serial0.present = "TRUE"'
        'serial0.startConnected = "TRUE"'
    )
    if ($Enable3D) {
        $settings += @('mks.enable3d = "TRUE"', 'svga.vramSize = "268435456"')
    }
    if ($SerialPipe) {
        $settings += @('serial0.fileType = "pipe"', "serial0.fileName = `"\\.\pipe\$SerialPipe`"",
            'serial0.pipe.endPoint = "server"', 'serial0.tryNoRxLoss = "TRUE"')
    } else {
        $settings += @('serial0.fileType = "file"', 'serial0.fileName = "serial.log"')
    }
    if ($DiskGiB) {
        $disk = Join-Path $folder 'gyos.vmdk'
        if (!(Test-Path -LiteralPath $disk)) {
            & $Tools['vmware-vdiskmanager'] -c -s "${DiskGiB}GB" -a lsilogic -t 0 $disk
            if ($LASTEXITCODE -ne 0) { throw "VMware disk creation failed with exit code $LASTEXITCODE." }
        }
        $settings += @('scsi0.present = "TRUE"', 'scsi0.virtualDev = "lsilogic"',
            'scsi0:0.present = "TRUE"', 'scsi0:0.fileName = "gyos.vmdk"')
    }
    [IO.File]::WriteAllLines($vmx, [string[]]$settings, [Text.UTF8Encoding]::new($false))
    Write-Host "VMware configuration and logs $folder"
    if ($Tools.vmrun) {
        $mode = if ($Headless) { 'nogui' } else { 'gui' }
        & $Tools.vmrun -T ws start $vmx $mode
        if ($LASTEXITCODE -ne 0) { throw "vmrun returned exit code $LASTEXITCODE." }
    } else {
        Start-Process -FilePath $Tools.vmware -ArgumentList @('-x', "`"$vmx`"") -WindowStyle Normal
    }
}
