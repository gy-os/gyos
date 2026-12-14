param(
    [ValidateSet('Patch','Minor','Major','None')][string]$Bump = 'Patch',
    [switch]$Publish,
    [switch]$DryRun
)
. "$PSScriptRoot/scripts/Gyos.ps1"
. "$PSScriptRoot/scripts/Version.ps1"
$current = Get-GyosVersion $script:Project
$version = Get-NextGyosVersion $current $Bump
Write-Host "Stable APT update $current -> $version (no ISO or VM)"
if ($DryRun) {
    Write-Host "Preview only. Publish to GitHub Pages = $Publish"
    return
}
$paths = Get-GyosPaths
if ($current -ne $version) {
    [void](Set-GyosVersion -Root $script:Project -NewVersion $version -SyncCargoLock)
}
& "$PSScriptRoot/check.ps1"
foreach ($task in 'build-shell','build-desktop','build-repo') {
    Write-Host "[$version] $task" -ForegroundColor Cyan
    Invoke-GyosWsl @('bash', "$($paths.Project)/scripts/linux/$task.sh", $paths.Project, $paths.Cache)
}
Invoke-GyosWsl @('bash', "$($paths.Project)/scripts/linux/verify-repo.sh", $paths.Project, $paths.Cache)
if ($Publish) {
    & "$PSScriptRoot/scripts/Publish-Repo.ps1"
} else {
    Write-Host "Stable $version staged locally. Run bun run publish to upload."
}
