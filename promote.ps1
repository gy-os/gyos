param(
    [string]$DevVersion,
    [string]$TargetVersion,
    [switch]$Publish,
    [switch]$DryRun
)
. "$PSScriptRoot/scripts/Gyos.ps1"
. "$PSScriptRoot/scripts/Version.ps1"

$paths = Get-GyosPaths

if ([string]::IsNullOrWhiteSpace($DevVersion)) {
    $detected = & wsl.exe --distribution $script:Distro --exec bash -c "ls -1 '$($paths.Cache)/repo/pool/trixie-dev/g/gyos/'gyos-shell_*_amd64.deb 2>/dev/null | xargs -r -n1 basename | sed -E 's/^gyos-shell_(.*)_amd64\.deb$/\1/' | sort -V | tail -n 1"
    if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($detected)) {
        throw "No ~dev packages found in $($paths.Cache)/repo/pool/trixie-dev/g/gyos/. Run .\dev-update.ps1 first."
    }
    $DevVersion = $detected.Trim()
}

if ([string]::IsNullOrWhiteSpace($TargetVersion)) {
    $TargetVersion = ($DevVersion -split '~')[0]
}
if ($TargetVersion -cnotmatch '^\d+\.\d+\.\d+$') {
    throw "Invalid TargetVersion '$TargetVersion'. Expected MAJOR.MINOR.PATCH."
}

if ($DryRun) {
    Write-Host "[dry-run] Would promote tested dev packages ($DevVersion) -> stable ($TargetVersion) without recompiling Rust."
    Write-Host "[dry-run] Would update workspace version files to $TargetVersion."
    if ($Publish) {
        Write-Host "[dry-run] Would publish repository to GitHub Pages (gh-pages)."
    }
    return
}

Write-Host "Promoting tested GYos dev packages ($DevVersion -> $TargetVersion) without recompiling..." -ForegroundColor Cyan
$cmdArgs = @('bash', "$($paths.Project)/scripts/linux/promote-dev.sh", $paths.Project, $paths.Cache, $DevVersion, $TargetVersion)
Invoke-GyosWsl $cmdArgs

[void](Set-GyosVersion -Root $script:Project -NewVersion $TargetVersion -SyncCargoLock)

if ($Publish) {
    & "$PSScriptRoot/scripts/Publish-Repo.ps1"
}

Write-Host "Promoted $DevVersion to stable $TargetVersion in trixie repository." -ForegroundColor Green
