[CmdletBinding(SupportsShouldProcess, ConfirmImpact='Medium')]
param([switch]$WslRoot)
. "$PSScriptRoot/scripts/Gyos.ps1"
if ($PSCmdlet.ShouldProcess('native GYos live-build directory', 'Remove build data and the Debian package cache')) {
    Invoke-GyosBuildTask 'clean' -WslRoot:$WslRoot
}
