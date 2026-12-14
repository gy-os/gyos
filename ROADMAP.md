# GYos Roadmap

| Version | Milestone | Outcome |
| --- | --- | --- |
| 0.1.0 | Foundation | Debian Trixie live system, ISO build, and automated VM verification |
| 0.2.0 | Graphics Foundation | labwc Wayland session with Mesa and XWayland |
| 0.3.0 | Desktop Core | Native shell, taskbar, and application launcher |
| 0.4.0 | Desktop Experience | Control center, notifications, tray, and desktop features |
| 0.5.0 | System Applications | [Settings, Files, Text Editor, Image Viewer and System Monitor](docs/applications.md) |
| 0.6.0 | Design and Personalization | [Color schemes, backgrounds, motion and accessibility](docs/desktop.md#personalization) |
| 0.7.0 | Installation | [Graphical Calamares installer, gtkgreet login, and reboot tests](docs/installation.md) |
| 0.8.0 | Software and Updates | [Software center, package sources, and updates](docs/software.md) |
| 0.9.0 | Optimization | [Stability, performance, security, multimedia, and diagnostics](docs/optimization.md) |
| 1.0.0 | Stable | [Complete installable, hardened Debian Trixie desktop ready for daily use](.brain/1.0.0.md) |
| 1.1.0 | Desktop Experience Overhaul | [Vercel-inspired monochrome dark identity, custom `gyos-greeter-ui`, customizable centered taskbar, PipeWire mixer, Thunar/Mousepad/xfce4-terminal, `.deb` installs, and Display/Devices settings](.brain/1.1.0.md) |
| 1.2.0 | In-OS System Updates & GitHub Pages APT Repo | [`gyos-desktop` package split, GPG-signed multi-suite APT repo (`trixie`/`trixie-dev`) on GitHub Pages, `Software Updater` channel switcher, local `.deb` dev builds, and zero-rebuild promotion](.brain/1.2.0.md) |
| 1.2.1 | VMware 3D Compatibility & `gyos` CLI | [VMware `vmwgfx` 3D rendering fix (`WLR_RENDERER=pixman` + `GSK_RENDERER=cairo` via `systemd --user` / D-Bus), `gyos` helper CLI (`gyos keyboard`), Settings keyboard layout switcher, and `-Enable3D` / `-Gui` VMware harness flags](.brain/1.2.1.md) |

Session, notification, display, and power management will use supported Linux, Wayland, D-Bus, and XDG interfaces. Native applications will build on existing system services and libraries. The [desktop interaction guide](docs/desktop.md) defines the Windows-inspired workflows introduced in 0.3.0 and extended with quick settings, notifications and a calendar in 0.4.0.
