param(
    [string]$RemoteUrl = 'https://github.com/gy-os/gyos.git',
    [string]$RepoSlug = 'gy-os/gyos'
)
. "$PSScriptRoot/Gyos.ps1"

$paths = Get-GyosPaths
Invoke-GyosWsl @('bash', "$($paths.Project)/scripts/linux/verify-repo.sh", $paths.Project, $paths.Cache)
$stageRoot = Join-Path $script:Project '.artifacts/gh-pages-stage'
if (Test-Path -LiteralPath $stageRoot) {
    Remove-Item -LiteralPath $stageRoot -Recurse -Force
}
[void][IO.Directory]::CreateDirectory($stageRoot)

try {
    $tarFile = Join-Path $script:Project '.artifacts/gh-pages-repo.tar'
    if (Test-Path -LiteralPath $tarFile) { Remove-Item -LiteralPath $tarFile -Force }

    $tarDirWsl = & wsl.exe --distribution $script:Distro --exec wslpath -u (Split-Path -Parent $tarFile)
    if ($LASTEXITCODE -ne 0) { throw 'Failed to resolve staging directory in WSL.' }
    $tarWsl = "$($tarDirWsl.Trim())/$(Split-Path -Leaf $tarFile)"
    Invoke-GyosWsl @('bash', '-c', "test -d '$($paths.Cache)/repo/dists' && tar -C '$($paths.Cache)/repo' -cf '$tarWsl' .")

    & git -c core.autocrlf=false clone --single-branch --branch gh-pages $RemoteUrl $stageRoot
    if ($LASTEXITCODE -ne 0) { throw 'Cannot fetch the existing gh-pages archive.' }
    & tar -xf $tarFile -C $stageRoot
    if ($LASTEXITCODE -ne 0) { throw 'Failed to unpack APT repository archive on host.' }
    Remove-Item -LiteralPath $tarFile -Force

    Push-Location $stageRoot
    try {
        & git config core.autocrlf false
        $gitUser = (& git config --get user.name 2>$null)
        $gitEmail = (& git config --get user.email 2>$null)
        if ([string]::IsNullOrWhiteSpace($gitUser)) { & git config user.name 'GYos Release Bot' }
        if ([string]::IsNullOrWhiteSpace($gitEmail)) { & git config user.email 'archive@gy-os.github.io' }

        & git add -A
        if ($LASTEXITCODE -ne 0) { throw 'Could not stage repository files.' }
        & git diff --cached --quiet
        if ($LASTEXITCODE -eq 0) { Write-Host 'Archive is already current.'; return }
        & git diff --cached --exit-code --diff-filter=MD -- pool
        if ($LASTEXITCODE -ne 0) { throw 'Refusing to overwrite published packages. Bump the version.' }
        & git commit -m 'Publish GYos APT repository' | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'git commit failed.' }
        & git push origin 'HEAD:gh-pages'
        if ($LASTEXITCODE -ne 0) { throw "git push to $RemoteUrl (gh-pages) failed." }
    } finally {
        Pop-Location
    }

    if (Get-Command gh -ErrorAction SilentlyContinue) {
        $prevEap = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        try {
            $null = & gh api "repos/$RepoSlug/pages" 2>&1
            if ($LASTEXITCODE -ne 0) {
                $createOut = & gh api -X POST "repos/$RepoSlug/pages" -f build_type=legacy -f 'source[branch]=gh-pages' -f 'source[path]=/' 2>&1
                if ($LASTEXITCODE -ne 0) {
                    Write-Warning "Pushed gh-pages, but GitHub Pages API activation returned non-zero ($createOut). Check Settings -> Pages on https://github.com/$RepoSlug/settings/pages."
                }
            }
            $pagesInfo = & gh api "repos/$RepoSlug/pages" --jq '.html_url' 2>$null
            if ($LASTEXITCODE -eq 0 -and $pagesInfo) {
                Write-Host "Published GYos APT repository to $pagesInfo" -ForegroundColor Green
            }
        } finally {
            $ErrorActionPreference = $prevEap
        }
    }
} finally {
    if (Test-Path -LiteralPath $stageRoot) {
        Remove-Item -LiteralPath $stageRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}
