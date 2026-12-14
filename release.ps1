param(
    [string]$Iso,
    [ValidateSet('Prompt', 'Patch', 'Minor', 'Major', 'None')][string]$Bump = 'Prompt',
    [switch]$WslRoot,
    [switch]$SkipBuild,
    [switch]$PublishRepo,
    [switch]$DryRun,
    [ValidateRange(60, 3600)][int]$TimeoutSeconds = 600
)
. "$PSScriptRoot/scripts/Gyos.ps1"
. "$PSScriptRoot/scripts/Version.ps1"

$currentVersion = Get-GyosVersion $script:Project
$effectiveBump = $Bump
if ($Iso -and $Bump -eq 'Prompt') {
    $effectiveBump = 'None'
}
if ($effectiveBump -eq 'Prompt') {
    $effectiveBump = Show-GyosVersionMenu $currentVersion
    if ($null -eq $effectiveBump) {
        Write-Host 'Release cancelled.'
        return
    }
}

$version = $currentVersion
if ($effectiveBump -ne 'None') {
    $version = Get-NextGyosVersion $currentVersion $effectiveBump
    Write-Host "Updating GYos version: $currentVersion -> $version ($effectiveBump)" -ForegroundColor Cyan
    [void](Set-GyosVersion -Root $script:Project -NewVersion $version -SyncCargoLock -DryRun:$DryRun)
    if ($DryRun) {
        if (!$SkipBuild) {
            Write-Host "  [dry-run] Would run .\iso.ps1 -WslRoot:`$$([bool]$WslRoot) for GYos $version"
        }
        Write-Host "  [dry-run] Would verify BIOS and UEFI TCG tests and publish releases/$version/<sha256>/"
        return
    }
    if (!$SkipBuild) {
        & "$PSScriptRoot/iso.ps1" -WslRoot:$WslRoot
    }
} elseif ($DryRun) {
    Write-Host "  [dry-run] Would verify and publish existing GYos $version release without version bump."
    return
}

if ($Iso) {
    $selected = Get-GyosIso $Iso
} else {
    $versionRoot = Join-Path $script:Project "releases/$version"
    $versionCandidate = Get-ChildItem -LiteralPath $versionRoot -Recurse -File -Filter "gyos-$version-amd64.iso" -ErrorAction SilentlyContinue |
        Where-Object { $_.Directory.Name -cmatch '^[0-9a-f]{64}$' } |
        Sort-Object LastWriteTimeUtc -Descending |
        Select-Object -First 1
    $selected = if ($versionCandidate) { $versionCandidate.FullName } else { Get-GyosIso '' }
}

$expectedName = "gyos-$version-amd64.iso"
$actualHash = (Get-FileHash -LiteralPath $selected -Algorithm SHA256).Hash.ToLowerInvariant()
$directory = Split-Path -Parent $selected
$expectedDirectory = Join-Path $script:Project "releases/$version/$actualHash"
if ([IO.Path]::GetFullPath($directory) -ne [IO.Path]::GetFullPath($expectedDirectory) -or
    (Split-Path -Leaf $selected) -ne $expectedName) {
    throw "The ISO is not a build candidate for GYos $version."
}
$checksums = Join-Path $directory 'SHA256SUMS'
if ((Get-Content -Raw -LiteralPath $checksums).Trim() -cne "$actualHash  $expectedName") {
    throw 'SHA256SUMS does not match the ISO.'
}
$manifest = Join-Path $directory "gyos-$version-amd64.packages"
if (!(Test-Path -LiteralPath $manifest -PathType Leaf)) { throw 'The package manifest is missing.' }

function Find-VerifiedReport {
    $logRoot = Join-Path $script:Project '.artifacts/tests'
    foreach ($file in (Get-ChildItem -LiteralPath $logRoot -Recurse -Filter result.json -File -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTimeUtc -Descending)) {
        $report = Get-Content -Raw -LiteralPath $file.FullName | ConvertFrom-Json
        if ($report.result -eq 'pass' -and $report.sha256 -ceq $actualHash -and
            $report.accelerator -eq 'tcg' -and $report.passed_firmware -contains 'bios' -and
            $report.passed_firmware -contains 'uefi') {
            return $file.Directory.FullName
        }
    }
}

$reportDirectory = Find-VerifiedReport
if (!$reportDirectory) {
    & "$PSScriptRoot/test.ps1" -Iso $selected -Tcg -TimeoutSeconds $TimeoutSeconds
    $reportDirectory = Find-VerifiedReport
}
if (!$reportDirectory) { throw 'The ISO is missing a passing BIOS and UEFI test report for TCG.' }
if ((Get-FileHash -LiteralPath $selected -Algorithm SHA256).Hash.ToLowerInvariant() -cne $actualHash) {
    throw 'The ISO changed during release verification.'
}

$evidence = Join-Path $directory 'verification'
if (!(Test-Path -LiteralPath $evidence)) {
    $stage = Join-Path $directory ('.verification.' + [guid]::NewGuid().ToString('N'))
    try {
        Copy-Item -LiteralPath $reportDirectory -Destination $stage -Recurse
        for ($attempt = 1; $attempt -le 3; $attempt++) {
            try {
                [IO.Directory]::Move($stage, $evidence)
                break
            } catch [IO.IOException], [UnauthorizedAccessException] {
                if (Test-Path -LiteralPath $evidence -PathType Container) { break }
                if ($attempt -eq 3) { throw }
                Start-Sleep -Seconds 1
            }
        }
    } finally {
        if (Test-Path -LiteralPath $stage) {
            $resolved = (Resolve-Path -LiteralPath $stage).Path
            if ($resolved -eq $stage -and [IO.Path]::GetDirectoryName($resolved) -eq $directory) {
                Remove-Item -LiteralPath $resolved -Recurse -Force
            }
        }
    }
}
$verified = Get-Content -Raw -LiteralPath (Join-Path $evidence 'result.json') | ConvertFrom-Json
if ($verified.result -ne 'pass' -or $verified.sha256 -cne $actualHash -or $verified.accelerator -ne 'tcg' -or
    $verified.passed_firmware -notcontains 'bios' -or $verified.passed_firmware -notcontains 'uefi') {
    throw 'The existing release verification does not match the ISO.'
}
Write-Host "Verified GYos release $directory"
if ($PublishRepo) {
    $paths = Get-GyosPaths
    Write-Host "Publishing GYos $version packages to GitHub Pages APT repository..." -ForegroundColor Cyan
    Invoke-GyosWsl @('bash', "$($paths.Project)/scripts/linux/build-repo.sh", '--suite', 'trixie', '--version', $version, $paths.Project, $paths.Cache)
    & "$PSScriptRoot/scripts/Publish-Repo.ps1"
}
