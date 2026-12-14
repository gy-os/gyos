param(
    [ValidateSet('Patch', 'Minor', 'Major', 'None')][string]$Bump = 'Patch',
    [string]$DevVersion,
    [switch]$Serve,
    [int]$Port = 8088,
    [switch]$Publish
)
. "$PSScriptRoot/scripts/Gyos.ps1"
. "$PSScriptRoot/scripts/Version.ps1"

$paths = Get-GyosPaths

if ([string]::IsNullOrWhiteSpace($DevVersion)) {
    $current = Get-GyosVersion $script:Project
    $base = Get-NextGyosVersion $current $Bump
    $maxNum = 0
    $listRaw = & wsl.exe --distribution $script:Distro --exec bash -c "ls -1 '$($paths.Cache)/repo/pool/trixie-dev/g/gyos/gyos-shell_${base}~dev.'*_amd64.deb 2>/dev/null || true"
    foreach ($line in ($listRaw -split "`n")) {
        if ($line -match "${base}~dev\.(\d+)_amd64\.deb") {
            $n = [int]$Matches[1]
            if ($n -gt $maxNum) { $maxNum = $n }
        }
    }
    $DevVersion = "$base~dev.$($maxNum + 1)"
}

if ($DevVersion -cnotmatch '^\d+\.\d+\.\d+~[a-z0-9.+~-]+$') {
    throw "Invalid DevVersion '$DevVersion'. Expected format X.Y.Z~dev.N."
}

Write-Host "Building GYos dev update package $DevVersion..." -ForegroundColor Cyan
Invoke-GyosWsl @('bash', "$($paths.Project)/scripts/linux/build-shell.sh", $paths.Project, $paths.Cache, $DevVersion)
Invoke-GyosWsl @('bash', "$($paths.Project)/scripts/linux/build-desktop.sh", $paths.Project, $paths.Cache, $DevVersion)
Invoke-GyosWsl @('bash', "$($paths.Project)/scripts/linux/build-repo.sh", '--suite', 'trixie-dev', '--version', $DevVersion, $paths.Project, $paths.Cache)

if ($Publish) {
    & "$PSScriptRoot/scripts/Publish-Repo.ps1"
}

if ($Serve) {
    Write-Host "Serving local GYos APT repository on port $Port (Ctrl+C to stop)..." -ForegroundColor Green
    Write-Host "  QEMU guest URL:   http://10.0.2.2:$Port" -ForegroundColor Yellow
    Write-Host "  Localhost URL:    http://127.0.0.1:$Port" -ForegroundColor Yellow
    & wsl.exe --distribution $script:Distro --exec python3 -m http.server $Port --bind 0.0.0.0 --directory "$($paths.Cache)/repo"
} else {
    Write-Host "Built dev update $DevVersion in local APT repository (suite: trixie-dev)." -ForegroundColor Green
    Write-Host "  Test locally:   .\dev-update.ps1 -DevVersion $DevVersion -Serve"
    Write-Host "  Promote later:  .\promote.ps1 -DevVersion $DevVersion -Publish"
}
