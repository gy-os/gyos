param([switch]$Install)
. "$PSScriptRoot/scripts/Gyos.ps1"
$paths = Get-GyosPaths
$missing = @(Invoke-GyosWsl @('bash', "$($paths.Project)/scripts/linux/doctor.sh", '--missing'))
if ($missing.Count) {
    Write-Host "Missing Debian packages $($missing -join ', ')"
    if (!$Install) { throw 'Use .\setup.ps1 -Install to install the missing packages.' }
    Invoke-GyosWsl @('sudo', '--', 'apt-get', 'update')
    Invoke-GyosWsl (@('sudo', '--', 'apt-get', 'install', '--no-install-recommends', '--') + $missing)
}
& "$PSScriptRoot/doctor.ps1"
