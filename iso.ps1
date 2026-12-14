param(
    [switch]$WslRoot,
    [switch]$SkipPackageBuild
)
. "$PSScriptRoot/scripts/Gyos.ps1"
$paths = Get-GyosPaths
if (!$SkipPackageBuild) {
    Invoke-GyosWsl @('bash', "$($paths.Project)/scripts/linux/build-shell.sh", $paths.Project, $paths.Cache)
    Invoke-GyosWsl @('bash', "$($paths.Project)/scripts/linux/build-desktop.sh", $paths.Project, $paths.Cache)
}
Invoke-GyosBuildTask 'build-iso' -WslRoot:$WslRoot
