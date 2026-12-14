# GYos

GYos is a Debian-based Linux system with its own desktop environment. Version **1.1.0** provides a complete, installable Debian Trixie desktop (`labwc` with dark server-side `GYos-Dark` decorations, Mesa, XWayland, `gyos-greeter-ui` login with user discovery, Calamares, a Vercel-inspired monochrome dark shell with centered customizable icon taskbar, categorized Start menu with power actions, desktop icon grid & right-click menus, PipeWire Volume Mixer popup + `pavucontrol`, `Thunar`, `Mousepad`, `xfce4-terminal`, native GTK4 **Settings** with `Display`/`Sound`/`Devices & Hardware`/`Taskbar & Desktop`, **System Monitor**, **Software** with local `.deb` installation, and **Software Updater**) hardened with a stateful `nftables` firewall, kernel sysctl defaults, `zram-tools`, GStreamer/PipeWire multimedia, and native Wayland screenshots.

Open Start or click **Install GYos** on the live desktop to install GYos onto a disk. Use **Software** to browse, install, remove, and inspect APT and Flatpak packages and sources, and **Software Updater** to review security and system updates before installing them via `pkexec`. [Software and updates](docs/software.md) · [Installation guide](docs/installation.md) · [Personalization guide](docs/desktop.md#personalization)

## Start GYos

Run these commands in PowerShell from the project directory.

```powershell
.\doctor.ps1
.\iso.ps1
.\test.ps1 -Tcg
.\test.ps1 -Mode Install -Tcg -TimeoutSeconds 1800
.\test.ps1 -Backend VMware -Firmware UEFI
.\release.ps1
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
