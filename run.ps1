param(
    [ValidateSet('Auto','Qemu','VMware')][string]$Backend = 'Auto',
    [ValidateSet('UEFI','BIOS')][string]$Firmware = 'UEFI',
    [switch]$Headless,
    [ValidateRange(0,128)][int]$DiskGiB = 0,
    [string]$Iso
)
. "$PSScriptRoot/scripts/Gyos.ps1"
$selected = Get-GyosIso $Iso
if ($Backend -eq 'Auto') {
    try { Invoke-GyosWsl @('qemu-system-x86_64', '--version') | Out-Null; $Backend = 'Qemu' }
    catch {
        if ($Headless -and !(Get-GyosVMware).vmrun) { throw }
        $vmware = Get-GyosVMware
        if (!$vmware.vmrun -and !$vmware.vmware) { throw }
        $Backend = 'VMware'
    }
}
if ($Backend -eq 'VMware') {
    Start-GyosVMware (Get-GyosVMware) $selected $Firmware -Headless:$Headless -DiskGiB $DiskGiB
    return
}
$paths = Get-GyosPaths
$isoWsl = Convert-GyosPath $selected
$arguments = @('python3', "$($paths.Project)/scripts/linux/vm.py", 'run', $isoWsl,
    $paths.Cache, '--firmware', $Firmware.ToLowerInvariant(), '--disk', "$DiskGiB")
if ($Headless) { $arguments += '--headless' }
Invoke-GyosWsl $arguments
