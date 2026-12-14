. "$PSScriptRoot/scripts/Gyos.ps1"
$paths = Get-GyosPaths
Invoke-GyosWsl @('bash', "$($paths.Project)/tests/packages.sh", $paths.Project, $paths.Cache)
