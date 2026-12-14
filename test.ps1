param(
    [string]$Iso,
    [ValidateSet('Qemu','VMware')][string]$Backend = 'Qemu',
    [ValidateSet('Both','UEFI','BIOS')][string]$Firmware = 'Both',
    [ValidateSet('Live','Install')][string]$Mode = 'Live',
    [ValidateRange(8,128)][int]$DiskGiB = 12,
    [ValidateRange(60,3600)][int]$TimeoutSeconds = 600,
    [switch]$Tcg,
    [switch]$Enable3D,
    [switch]$Gui = $true
)
. "$PSScriptRoot/scripts/Gyos.ps1"
$selected = Get-GyosIso $Iso
if ($Backend -eq 'VMware') {
    if ($Mode -eq 'Install') { throw 'Automated install tests use the QEMU backend.' }
    $firmwares = if ($Firmware -eq 'Both') { @('BIOS','UEFI') } else { @($Firmware) }
    foreach ($fw in $firmwares) {
        & "$PSScriptRoot/scripts/Test-VMware.ps1" $selected $fw $TimeoutSeconds -Enable3D:$Enable3D -Gui:$Gui
    }
    return
}
$paths = Get-GyosPaths
$isoWsl = Convert-GyosPath $selected
$vmMode = if ($Mode -eq 'Install') { 'install' } else { 'test' }
$arguments = @('python3', "$($paths.Project)/scripts/linux/vm.py", $vmMode, $isoWsl,
    $paths.Cache, '--firmware', $Firmware.ToLowerInvariant(), '--timeout', "$TimeoutSeconds")
if ($Mode -eq 'Install') { $arguments += @('--disk', "$DiskGiB") }
if ($Tcg) { $arguments += '--tcg' }
Invoke-GyosWsl $arguments
