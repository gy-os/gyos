param([switch]$WslRoot, [ValidateRange(60,3600)][int]$TimeoutSeconds = 600)
$ErrorActionPreference = 'Stop'
& "$PSScriptRoot/doctor.ps1"
& "$PSScriptRoot/build.ps1" -WslRoot:$WslRoot
& "$PSScriptRoot/test.ps1" -TimeoutSeconds $TimeoutSeconds
