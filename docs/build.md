# Build and local release

## Environment

Use PowerShell on Windows and Debian Trixie amd64 under WSL2. The scripts derive the Linux project path through `wslpath`. The default WSL distribution name is `Debian`. Set `GYOS_WSL_DISTRO` for the current PowerShell session if it has a different name.

| Command | Purpose |
| --- | --- |
| `.\setup.ps1` | Identify missing host dependencies and check the environment |
| `.\setup.ps1 -Install` | Install missing Debian host packages through APT |
| `.\doctor.ps1` | Check WSL, architecture, packages, storage, KVM, and VMware |
| `.\build.ps1` or `.\iso.ps1` | Build and stage the live ISO |
| `.\dev.ps1` | Check the environment, build the ISO, and run QEMU tests |
| `.\test.ps1 -Tcg` | Verify the live ISO with BIOS and UEFI in QEMU using TCG |
| `.\test.ps1 -Mode Install -Tcg -TimeoutSeconds 1800` | Install onto 12 GiB virtual disks and verify no-ISO reboot and persistence in BIOS and UEFI |
| `.\test.ps1 -Backend VMware -Firmware UEFI` | Verify the graphical session and Calamares launch in VMware Workstation |
| `.\release.ps1` | Interactive terminal menu to bump `Patch` / `Minor` / `Major` or keep the current version, rebuild the ISO, verify BIOS/UEFI TCG checks and checksums (pass `-PublishRepo` to also push `trixie` packages to `gh-pages`) |
| `.\dev-update.ps1` | Build an incremental `X.Y.Z~dev.N` update (`gyos-shell` + `gyos-desktop`) into suite `trixie-dev` without touching Stable (`-Serve` for local HTTP tests, `-Publish` for `gh-pages`) |
| `.\promote.ps1` | Repack the latest tested `~dev` packages into clean `X.Y.Z` Stable in `< 1s` without recompiling Rust and sync workspace version metadata (`-Publish` to update `gh-pages`) |
| `.\clean.ps1 -WhatIf` | Preview native live-build cache cleanup |
| `.\clean.ps1` | Clean native live-build working data, cache, and logs |

The build runs live-build in a private mount namespace. By default it uses Debian `sudo`. An authorized `-WslRoot` invocation uses WSL's root entry point. Host package installation through `setup.ps1 -Install` uses the normal interactive APT prompt.

Each build copies the project configuration into the native Linux cache and assigns Linux permissions before live-build consumes it. This is also where live-build creates chroots, symlinks, and boot components. Bootstrap and downloaded Debian packages can be reused. A lock serializes building and cleaning. The build verifies signatures on the official Trixie, Trixie Updates, and Trixie Security archives. The package manifest captures the build's package versions. Byte-for-byte reproduction would require pinned archive snapshots and a fixed build time.

The PowerShell build compiles the Cargo workspace as the regular WSL user (`build-shell.sh`), packages GYos system configuration defaults and APT keyring/sources into `gyos-desktop` (`build-desktop.sh`), and installs both `.deb` packages into the live ISO (`build-iso.sh`). To publish signed `trixie` and `trixie-dev` APT feeds (`Packages.gz`, `Release`, `Release.gpg`, `InRelease`) to `https://gy-os.github.io/gyos/`, run `.\dev-update.ps1 -Publish`, `.\promote.ps1 -Publish`, or `.\release.ps1 -PublishRepo`. Keep private GPG keys strictly in WSL `~/.config/gyos/gnupg`.

## Release evidence

`releases/<version>/<iso-sha256>/` contains the ISO, package manifest, SHA-256 checksum, build log, and El Torito report. The build publishes the directory after validating its boot entries and checksum.

`release.ps1` verifies the candidate and attaches the QEMU report and captures under `verification/`. It runs a new BIOS and UEFI check with TCG if matching evidence is unavailable. The release is local. Review the package licensing and corresponding-source requirements before public distribution. [Licensing notes](licensing.md)

## Alternate build host

If a WSL kernel blocks the required chroot or mount operations, use a Debian Trixie amd64 VM. Copy an export of the Windows project to the VM and install the required tools. Run `bash scripts/linux/build-shell.sh "$PWD" "$HOME/.cache/gyos"` as the regular user, then run `sudo unshare --mount --propagation private -- bash scripts/linux/build-iso.sh "$PWD" "$HOME/.cache/gyos"` from the exported project. Use a native ext4 filesystem for the build cache. Copy the completed release directory back to the Windows workspace.

[Debian Live Manual](https://live-team.pages.debian.net/live-manual/html/live-manual.en.html) · [Debian Trixie lb config reference](https://manpages.debian.org/trixie/live-build/lb_config.1.en.html)
