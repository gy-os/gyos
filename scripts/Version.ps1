$ErrorActionPreference = 'Stop'

function Get-GyosVersion([Parameter(Mandatory)][string]$Root) {
    $path = Join-Path $Root 'VERSION'
    if (!(Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "VERSION file not found under $Root."
    }
    $version = (Get-Content -Raw -LiteralPath $path).Trim()
    if ($version -cnotmatch '^\d+\.\d+\.\d+$') {
        throw "Invalid VERSION format '$version'. Expected MAJOR.MINOR.PATCH."
    }
    $version
}

function Get-NextGyosVersion {
    param(
        [Parameter(Mandatory)][string]$Current,
        [ValidateSet('Patch', 'Minor', 'Major', 'None')][string]$Bump = 'None'
    )
    if ($Current -cnotmatch '^(\d+)\.(\d+)\.(\d+)$') {
        throw "Invalid version '$Current'. Expected MAJOR.MINOR.PATCH."
    }
    $major = [int]$Matches[1]
    $minor = [int]$Matches[2]
    $patch = [int]$Matches[3]
    switch ($Bump) {
        'Patch' { return "$major.$minor.$($patch + 1)" }
        'Minor' { return "$major.$($minor + 1).0" }
        'Major' { return "$($major + 1).0.0" }
        'None'  { return $Current }
    }
}

function Show-GyosVersionMenu([Parameter(Mandatory)][string]$Current) {
    $patchVer = Get-NextGyosVersion $Current 'Patch'
    $minorVer = Get-NextGyosVersion $Current 'Minor'
    $majorVer = Get-NextGyosVersion $Current 'Major'

    $options = @(
        @{ Key = 'Patch'; Label = "Patch   ($Current -> $patchVer)  - Bugfixes & small updates" }
        @{ Key = 'Minor'; Label = "Minor   ($Current -> $minorVer)  - New features, backwards-compatible" }
        @{ Key = 'Major'; Label = "Major   ($Current -> $majorVer)  - Milestone or breaking changes" }
        @{ Key = 'None';  Label = "Keep    ($Current)               - Verify/release current version" }
        @{ Key = $null;   Label = "Cancel  - Abort release" }
    )

    $useArrowMenu = $false
    try {
        if (-not [Console]::IsInputRedirected -and $Host.UI -and $Host.UI.RawUI -and $Host.Name -eq 'ConsoleHost') {
            $useArrowMenu = $true
        }
    } catch {
        $useArrowMenu = $false
    }

    if ($useArrowMenu) {
        $selected = 0
        Write-Host ""
        Write-Host "GYos Release Version Selection (current: $Current)" -ForegroundColor Cyan
        Write-Host "Use Up/Down arrows + Enter, keys 1-5, or Esc to cancel:" -ForegroundColor DarkGray
        $menuTop = [Console]::CursorTop
        for ($i = 0; $i -lt $options.Count; $i++) { Write-Host "" }

        while ($true) {
            [Console]::SetCursorPosition(0, $menuTop)
            for ($i = 0; $i -lt $options.Count; $i++) {
                $prefix = if ($i -eq $selected) { ' > ' } else { '   ' }
                $line = "$prefix$($i + 1)) $($options[$i].Label)"
                $pad = [Math]::Max(0, [Console]::WindowWidth - 1 - $line.Length)
                $line = $line + (' ' * $pad)
                if ($i -eq $selected) {
                    Write-Host $line -ForegroundColor Black -BackgroundColor Cyan
                } else {
                    Write-Host $line
                }
            }
            $keyInfo = $Host.UI.RawUI.ReadKey('NoEcho,IncludeKeyDown')
            switch ($keyInfo.VirtualKeyCode) {
                38 { $selected = ($selected - 1 + $options.Count) % $options.Count } # Up
                40 { $selected = ($selected + 1) % $options.Count }                 # Down
                13 { Write-Host ""; return $options[$selected].Key }                # Enter
                27 { Write-Host ""; return $null }                                  # Escape
                default {
                    switch ($keyInfo.Character) {
                        '1' { Write-Host ""; return $options[0].Key }
                        '2' { Write-Host ""; return $options[1].Key }
                        '3' { Write-Host ""; return $options[2].Key }
                        '4' { Write-Host ""; return $options[3].Key }
                        '5' { Write-Host ""; return $null }
                        'q' { Write-Host ""; return $null }
                        'Q' { Write-Host ""; return $null }
                    }
                }
            }
        }
    }

    Write-Host ""
    Write-Host "GYos Release Version Selection (current: $Current)" -ForegroundColor Cyan
    for ($i = 0; $i -lt $options.Count; $i++) {
        Write-Host "  $($i + 1)) $($options[$i].Label)"
    }
    while ($true) {
        $choice = (Read-Host 'Select [1-5]').Trim()
        switch -Regex ($choice) {
            '^1$|^patch$'  { return 'Patch' }
            '^2$|^minor$'  { return 'Minor' }
            '^3$|^major$'  { return 'Major' }
            '^4$|^keep$|^none$' { return 'None' }
            '^5$|^q$|^quit$|^cancel$' { return $null }
            default { Write-Host 'Please enter 1, 2, 3, 4, or 5.' -ForegroundColor Yellow }
        }
    }
}

function Update-GyosLfFile {
    param(
        [Parameter(Mandatory)][string]$Root,
        [Parameter(Mandatory)][string]$RelativePath,
        [Parameter(Mandatory)][scriptblock]$Transform,
        [switch]$DryRun
    )
    $fullPath = Join-Path $Root $RelativePath
    if (!(Test-Path -LiteralPath $fullPath -PathType Leaf)) {
        throw "Versioned file not found: $RelativePath ($fullPath)"
    }
    $original = [IO.File]::ReadAllText($fullPath, [Text.UTF8Encoding]::new($false))
    $normalized = $original -replace "`r`n", "`n"
    $updated = (& $Transform $normalized) -replace "`r`n", "`n"
    if ($DryRun) {
        Write-Host "  [dry-run] Would update $RelativePath"
        return
    }
    [IO.File]::WriteAllText($fullPath, $updated, [Text.UTF8Encoding]::new($false))
    Write-Host "  Updated $RelativePath"
}

function Replace-GyosPattern {
    param(
        [Parameter(Mandatory)][string]$Content,
        [Parameter(Mandatory)][string]$Pattern,
        [Parameter(Mandatory)][string]$Replacement,
        [Parameter(Mandatory)][string]$Context,
        [System.Text.RegularExpressions.RegexOptions]$Options = [System.Text.RegularExpressions.RegexOptions]::None
    )
    $regex = [regex]::new($Pattern, $Options)
    if (-not $regex.IsMatch($Content)) {
        throw "Expected version pattern not found in $Context ($Pattern)."
    }
    $regex.Replace($Content, $Replacement)
}

function Set-GyosVersion {
    param(
        [Parameter(Mandatory)][string]$Root,
        [Parameter(Mandatory)][string]$NewVersion,
        [switch]$SyncCargoLock,
        [switch]$DryRun
    )
    if ($NewVersion -cnotmatch '^\d+\.\d+\.\d+$') {
        throw "Invalid target version '$NewVersion'. Expected MAJOR.MINOR.PATCH."
    }
    $isoVolume = 'GYOS_' + ($NewVersion -replace '\.', '_') + '_AMD64'
    $updatedFiles = New-Object 'System.Collections.Generic.List[string]'

    $specs = @(
        @{
            Path = 'VERSION'
            Transform = {
                param($text)
                if ($text -cnotmatch '^\d+\.\d+\.\d+\s*$') {
                    throw "Unexpected VERSION content."
                }
                "$NewVersion`n"
            }
        }
        @{
            Path = 'Cargo.toml'
            Transform = {
                param($text)
                Replace-GyosPattern -Content $text -Context 'Cargo.toml' `
                    -Pattern '(?ms)(^\[workspace\.package\].*?^version\s*=\s*")\d+\.\d+\.\d+(")' `
                    -Replacement "`${1}$NewVersion`${2}"
            }
        }
        @{
            Path = 'config/live/auto/config'
            Transform = {
                param($text)
                Replace-GyosPattern -Content $text -Context 'config/live/auto/config' `
                    -Pattern '--iso-volume\s+GYOS_[0-9_]+_AMD64' `
                    -Replacement "--iso-volume $isoVolume"
            }
        }
        @{
            Path = 'config/live/config/includes.chroot/etc/os-release'
            Transform = {
                param($text)
                $t = Replace-GyosPattern -Content $text -Context 'etc/os-release PRETTY_NAME' `
                    -Pattern '(?m)^PRETTY_NAME="GYos [^"]*"' `
                    -Replacement "PRETTY_NAME=`"GYos $NewVersion`""
                $t = Replace-GyosPattern -Content $t -Context 'etc/os-release VERSION' `
                    -Pattern '(?m)^VERSION="[^"]*"' `
                    -Replacement "VERSION=`"$NewVersion`""
                Replace-GyosPattern -Content $t -Context 'etc/os-release VERSION_ID' `
                    -Pattern '(?m)^VERSION_ID="[^"]*"' `
                    -Replacement "VERSION_ID=`"$NewVersion`""
            }
        }
        @{
            Path = 'config/live/config/includes.chroot/etc/issue'
            Transform = {
                param($text)
                Replace-GyosPattern -Content $text -Context 'etc/issue' `
                    -Pattern '^GYos [^\r\n]*' `
                    -Replacement "GYos $NewVersion \n \l"
            }
        }
        @{
            Path = 'config/live/config/includes.chroot/etc/calamares/branding/gyos/branding.desc'
            Transform = {
                param($text)
                $t = Replace-GyosPattern -Content $text -Context 'branding.desc version' `
                    -Pattern '(?m)^(\s*version:\s*)\S+' `
                    -Replacement "`${1}$NewVersion"
                $t = Replace-GyosPattern -Content $t -Context 'branding.desc shortVersion' `
                    -Pattern '(?m)^(\s*shortVersion:\s*)\S+' `
                    -Replacement "`${1}$NewVersion"
                $t = Replace-GyosPattern -Content $t -Context 'branding.desc versionedName' `
                    -Pattern '(?m)^(\s*versionedName:\s*)GYos\s+\S+' `
                    -Replacement "`${1}GYos $NewVersion"
                Replace-GyosPattern -Content $t -Context 'branding.desc shortVersionedName' `
                    -Pattern '(?m)^(\s*shortVersionedName:\s*)GYos\s+\S+' `
                    -Replacement "`${1}GYos $NewVersion"
            }
        }
        @{
            Path = 'config/live/config/includes.chroot/etc/calamares/branding/gyos/welcome.svg'
            Transform = {
                param($text)
                Replace-GyosPattern -Content $text -Context 'welcome.svg' `
                    -Pattern '>GYos\s+\d+\.\d+\.\d+<' `
                    -Replacement ">GYos $NewVersion<"
            }
        }
    )

    foreach ($spec in $specs) {
        Update-GyosLfFile -Root $Root -RelativePath $spec.Path -Transform $spec.Transform -DryRun:$DryRun
        $updatedFiles.Add($spec.Path)
    }

    if ($SyncCargoLock) {
        if ($DryRun) {
            Write-Host '  [dry-run] Would sync Cargo.lock offline via WSL (cargo update --workspace --offline)'
        } else {
            if (!(Get-Command Invoke-GyosWsl -ErrorAction SilentlyContinue)) {
                throw 'SyncCargoLock requires scripts/Gyos.ps1 to be loaded.'
            }
            $rootWsl = Convert-GyosPath $Root
            $cmd = "export PATH=`"`$HOME/.cargo/bin:`$PATH`" CARGO_TARGET_DIR=`"`$HOME/.cache/gyos/cargo-target`"; cd '$rootWsl' && cargo update --workspace --offline"
            Invoke-GyosWsl @('bash', '-c', $cmd)
            $updatedFiles.Add('Cargo.lock')
            Write-Host '  Updated Cargo.lock'
        }
    }

    $updatedFiles.ToArray()
}
