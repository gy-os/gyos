# Architecture

## Boot and runtime

GRUB boots x86-64 systems through BIOS or UEFI. In the live image, the menu exposes a serial console and selects the live entry after five seconds. The stock Debian kernel loads the live initramfs. Debian live-boot combines the ISO's SquashFS with a temporary root overlay. systemd starts the graphical target by default. The failsafe entry boots the multi-user target with `nomodeset`. Live filesystem changes are temporary.

On an installed system, GRUB boots directly from the disk's root partition (`ext4`, `btrfs`, or `xfs`) using UUIDs in `/etc/fstab` and a regenerated `initramfs-tools` (`zstd`) image. Both BIOS (`grub-pc-bin`, `i386-pc`) and UEFI (`grub-efi-amd64-bin`, `x86_64-efi` with `bootx64.efi` fallback) payloads are preinstalled so offline installation works without network access.

`systemd-networkd` configures wired interfaces through DHCP. `systemd-resolved` uses DNS information supplied by DHCP. `nftables` enforces a stateful workstation firewall (`/etc/nftables.conf`), `/etc/sysctl.d/90-gyos-hardening.conf` applies kernel/network hardening defaults, `zram-tools` configures compressed `zstd` RAM swap, journald storage is capped under `/etc/systemd/journald.conf.d/20-gyos.conf`, and APT uses the official Debian archives for Trixie, updates, and security updates with `20-gyos-updates` and `10-gyos.pref`. Optional sandboxed applications are supported via `flatpak`, `xdg-desktop-portal`, and `xdg-desktop-portal-gtk` (with Flathub strictly opt-in).

GYos sets the system identity in `os-release`, the hostname, the console banner, and ISO metadata. In the live environment, `agetty` opens a local PAM session on VT1 and `ttyS0` for `gyos`, whose password is locked and who has no administrative group memberships. On an installed system, live autologin drop-ins are removed and the user created in Calamares authenticates with credentials and administers the system via `sudo`.

## Graphical session and login

`greetd` manages VT7. In the live image, `[initial_session]` opens `labwc` once as `gyos`, and `[default_session]` runs `/usr/local/bin/gyos-greeter`. On an installed system, `[initial_session]` is removed so every boot presents the native GTK4 `gyos-greeter-ui` login screen (`/usr/local/bin/gyos-greeter` inside `labwc -C /etc/greetd/labwc` as `_greetd`), which discovers local accounts from `/etc/passwd`, focuses the password entry for immediate login, and keeps the session selector and Reboot/Shut down controls discreetly in the bottom-right corner.

Both `gyos-greeter` and `gyos-session` source `/etc/default/keyboard` and export `XKB_DEFAULT_*` for Wayland keyboard layout support. PAM and logind manage session activation and access to input and DRM devices. `labwc` provides the Wayland compositor and starts XWayland on demand. Mesa supplies Wayland EGL and X11 GLX, with automatic fallback to Pixman (`WLR_RENDERER=pixman`) when a virtual display lacks hardware GL/GBM support.

In the live session, `/etc/xdg/labwc/autostart` opens `xfce4-terminal` alongside the GYos background, desktop icon layer, and taskbar shell. On an installed system (`/run/live/medium` absent), no automatic terminal is launched at login. In both sessions, `autostart` sources any saved `~/.config/gyos/display.sh` (`wlr-randr`) layout and launches `/usr/libexec/polkit-mate-authentication-agent-1` (`mate-polkit`) so polkit prompts work graphically under `labwc`. `labwc` uses server-side `GYos-Dark` window decorations (`minimize`, `maximize`, `close`) while `/etc/xdg/gtk-3.0/settings.ini` and `/etc/xdg/gtk-4.0/settings.ini` enable global dark mode across native and third-party apps. The native GYos shell uses GTK4 Layer Shell for the centered customizable taskbar, desktop background, interactive desktop icon grid (`Layer::Bottom`), categorized Start menu, PipeWire Volume Mixer popup, quick settings, calendar, and status-notifier tray, delegating notifications to SwayNotificationCenter.

The `gyos-shell` package installs `gyos-shell`, `gyos-greeter-ui`, `gyos-apps`, and desktop entries covering `Settings`, `Files` (`thunar`), `Terminal` (`xfce4-terminal --disable-server`), `Text Editor` (`mousepad`), `Image Viewer`, `System Monitor`, `Software`, and `Software Updater` sharing preferences via GSettings schema `org.gyos.Desktop`. Its companion package `gyos-desktop` delivers all permanent GYos system defaults (`labwc` config, `GYos-Dark`, `XDG_CONFIG_DIRS=/etc/xdg/gyos` overrides, polkit rules, runtime wrappers including `/usr/local/libexec/gyos-pkg-helper`, and `/etc/apt/sources.list.d/gyos.sources` + `/usr/share/keyrings/gyos-archive-keyring.gpg`) so installed systems receive full GYos updates directly via APT without flashing a new ISO.

[labwc in Debian Trixie](https://manpages.debian.org/trixie/labwc/labwc.1.en.html) · [greetd configuration](https://manpages.debian.org/trixie/greetd/greetd.5.en.html)

## Appearance

The shared Rust library in `crates/gyos-shell/src/lib.rs` generates GTK color definitions from per-user GSettings preferences. Each process listens for changes and reloads its CSS provider. System mode reads `org.gnome.desktop.interface color-scheme`. The shell writes notification colors to `$XDG_RUNTIME_DIR/gyos-notifications.css` and requests a SwayNotificationCenter CSS reload. Both `gyos-shell`, `gyos-apps`, `gyos-greeter-ui`, and Calamares (`branding/gyos`) share the monochrome Vercel dark (`#0a0a0a`, `#111111`, `#fafafa`) palette and minimal `G` emblem.

## Repository

| Path | Contents |
| --- | --- |
| `config/desktop/` | Packaged GYos desktop defaults, XDG overrides (`etc/xdg/gyos/`), polkit actions, `gyos.sources`, and archive public keyring (`gyos-desktop`) |
| `config/live/` | Debian live-build configuration, package lists (`foundation`, `graphics`, `desktop`, `system`, `installer`), hooks, Calamares branding/configs, live `includes.chroot`, and runtime scripts |
| `crates/gyos-shell/` | Native desktop shell, desktop icon layer, system tray, greeter, and system applications (`gyos-shell`) |
| `scripts/` | PowerShell entrypoints, `Publish-Repo.ps1`, and Linux build/repo/promote/VM orchestration scripts |
| `scripts/Gyos.ps1` | Shared PowerShell functions |
| `tests/guest/` | Guest graphics and installer launch probe shared by QEMU and VMware |
| `docs/` | Architecture, installation, build, testing, desktop, applications, and licensing |
| `.brain/` | Development notes and verification results |
| `releases/` | ISO images, evidence, and package manifests |
| `.artifacts/` | Generated VM configuration and test logs |

## Decisions

1. **Debian Trixie and live-build.** Debian provides the package archives, initramfs, kernel, and bootloader. live-build generates a hybrid BIOS and UEFI ISO.
2. **Calamares with split package lists.** `system.list.chroot` pins permanent OS/bootloader/greeter dependencies while `installer.list.chroot` isolates live-only installer packages (`calamares`, Qt6 QML/SVG plugins, `x11-xserver-utils`, `squashfs-tools`) so Calamares purges only live-specific packages cleanly.
3. **Native `gyos-greeter-ui` on `greetd` + `labwc`.** Installed boots stay pure Wayland using a native GTK4 `greetd` IPC client inside an isolated `labwc` greeter configuration, matching the GYos Vercel dark palette with automatic user discovery and zero X11 display-manager overhead.
5. **Split `gyos-desktop` package & GitHub Pages APT repository.** Separating live-only ISO assets (`config/live/`) from updatable GYos defaults (`config/desktop/` -> `gyos-desktop`, using `/etc/xdg/gyos` via `XDG_CONFIG_DIRS` to avoid overwriting upstream Debian package files such as `thunar-data`'s `uca.xml`) enables full in-OS GYos updates from GPG-signed suites (`trixie` Stable and `trixie-dev` Dev) on `https://gy-os.github.io/gyos/`.

[Debian Live Manual](https://live-team.pages.debian.net/live-manual/html/live-manual.en.html) · [labwc package](https://packages.debian.org/trixie/labwc) · [GTK4 Layer Shell package](https://packages.debian.org/trixie/libgtk4-layer-shell-dev)
