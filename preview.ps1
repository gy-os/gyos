. "$PSScriptRoot/scripts/Gyos.ps1"
$paths = Get-GyosPaths
Invoke-GyosWsl @('bash', "$($paths.Project)/tests/preview.sh",$paths.Project,$paths.Cache)
Write-Host "GTK captures saved in .artifacts/preview"
