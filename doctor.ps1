. "$PSScriptRoot/scripts/Gyos.ps1"
$vmware = Get-GyosVMware
if ($vmware.Count) {
    foreach ($tool in ($vmware.Keys | Sort-Object)) { Write-Host "$tool $($vmware[$tool])" }
} else { Write-Host 'VMware Workstation was not found.' }
$paths = Get-GyosPaths
Invoke-GyosWsl @('bash', "$($paths.Project)/scripts/linux/doctor.sh", $paths.Cache)
