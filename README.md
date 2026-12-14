# GYos

GYos is a Debian-based Linux system with its own desktop environment. Version **1.2.1** fixes desktop/compositor rendering when VMware 3D acceleration (`vmwgfx`) is enabled (routing `labwc` through Pixman and GTK4 apps/greeter through Cairo, imported into `systemd --user` and D-Bus activation), adds the user-friendly `gyos` CLI (`gyos keyboard de`, `gyos shell`, `gyos update`, `gyos channel`, `gyos install`, `gyos display`, `gyos logs`, `gyos info`), and adds an interactive Keyboard layout selector in **Settings -> Taskbar & Desktop**. It builds on **1.2.0** direct in-OS updates via the GPG-signed Debian APT repository on GitHub Pages (`https://gy-os.github.io/gyos/`). Source code and package feeds live at [github.com/gy-os/gyos](https://github.com/gy-os/gyos).

Open Start or click **Install GYos** on the live desktop to install GYos onto a disk. Use **Software** to browse, install, remove, and inspect APT and Flatpak packages and sources, and **Software Updater** to review security and system updates before installing them via `pkexec`. [Software and updates](docs/software.md) · [Installation guide](docs/installation.md) · [Personalization guide](docs/desktop.md#personalization)

## Start GYos

Run these commands in PowerShell from the project directory.

```powershell
.\doctor.ps1
.\iso.ps1
.\test.ps1 -Tcg
.\test.ps1 -Mode Install -Tcg -TimeoutSeconds 1800
.\test.ps1 -Backend VMware -Firmware UEFI
.\test.ps1 -Backend VMware -Firmware UEFI -Enable3D -Gui
.\dev-update.ps1 -Serve
.\promote.ps1 -Publish
.\release.ps1 -PublishRepo
.\run.ps1
```

The ISO build runs live-build in a private WSL mount namespace with root privileges. It uses Debian `sudo` by default. For an explicitly authorized WSL root invocation, use `-WslRoot`.

- [Optimization and security](docs/optimization.md)
- [Software and updates](docs/software.md)
- [Installation guide](docs/installation.md)
- [Build and release](docs/build.md)
- [QEMU and VMware testing](docs/testing.md)
- [Architecture](docs/architecture.md)
- [Desktop interaction](docs/desktop.md)
- [System applications](docs/applications.md)
- [Roadmap](ROADMAP.md)
- [Project license](LICENSE) and [Debian packaging notices](docs/licensing.md)

The local release records its QEMU live and installation checks in `verification/` beside the ISO under `releases/`. Running `.\release.ps1` opens a terminal menu to bump the **Patch**, **Minor**, or **Major** version across `VERSION`, `Cargo.toml`/`Cargo.lock`, ISO volume metadata, `/etc/os-release`, `/etc/issue`, and Calamares branding (`branding.desc`, `welcome.svg`), rebuilds the ISO automatically, and verifies BIOS/UEFI TCG evidence (pass `-Bump None` to verify the existing version or `-Bump Patch|Minor|Major -DryRun` to preview changes non-destructively). QEMU starts with OVMF (UEFI) by default. In the live session, the graphical session opens for the unprivileged user `gyos`. On an installed system, `gtkgreet` prompts for the account created during setup. Click Start or press Super to find applications. Use the bottom taskbar to switch, minimize, and restore windows. The guest text console is on VT1 and the graphical session is on VT7. The GRUB failsafe entry boots directly to text mode.
