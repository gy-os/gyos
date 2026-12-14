# Installation

GYos uses Calamares (`3.3.14-1`) with custom GYos branding to install the complete Debian Trixie desktop system onto BIOS (MSDOS/MBR) and UEFI (GPT) disks.

## Launching the installer

In the live session, **Install GYos** is available both as a desktop shortcut (`Layer::Bottom` button in the top-left corner of the desktop) and in the Start menu (`org.gyos.installer.desktop`).

`/usr/local/bin/gyos-installer` grants temporary local root XWayland access (`xhost +si:localuser:root`, revoked on exit) and runs `/usr/local/libexec/gyos-calamares` via `pkexec`. In the live session only, `/etc/polkit-1/rules.d/49-gyos-live-installer.rules` permits the unprivileged live user `gyos` to launch `org.gyos.installer.run`. The wrapper temporarily moves live-boot's `/etc/fstab` aside while Calamares runs so `kpmcore` does not treat live entries as target mounts, and forces `en_US.UTF-8` with `QT_QPA_PLATFORM=xcb`.

## Installer steps

The Calamares workflow stays in English and guides through:

1. **Welcome**: Checks minimum requirements (at least 6 GiB disk space, 1 GiB RAM, and root execution) and language selection.
2. **Location**: Region, timezone, and locale configuration (`locale.conf` defaults to `Europe/London` without GeoIP network lookups; `localecfg` generates the chosen locale in `/etc/locale.gen`).
3. **Keyboard**: Keyboard model and layout selection writing `/etc/default/keyboard` and `/etc/X11/xorg.conf.d/00-keyboard.conf`. Both `gyos-greeter` and `gyos-session` source `/etc/default/keyboard` and export `XKB_DEFAULT_*` for `labwc`.
4. **Partitions**: Automatic partitioning (**Erase disk** with `ext4`, `btrfs`, or `xfs`, optional swap, and optional LUKS encryption) as well as **Manual partitioning**. UEFI installations create a `300 MiB` FAT32 EFI System Partition mounted at `/boot/efi`.
5. **Users**: Full name, login username (`root` and `gyos` forbidden to avoid collision with live user cleanup), computer hostname (`gyos-${cpu}` template), and account password (minimum 6 characters). The created user is added to `sudo`, `users`, `audio`, `video`, `plugdev`, `netdev`, `bluetooth`, `cdrom`, and `dip`. Direct root login remains disabled (`setRootPassword: false`) and autologin is disabled (`doAutologin: false`).
6. **Summary & Install**: Reviews planned disk and account changes, unpacks `/run/live/medium/live/filesystem.squashfs`, generates `/etc/machine-id` and `/etc/fstab`, configures locale/keyboard/user/hostname, removes `gyos`, purges live-only packages, runs post-install cleanup, regenerates `initramfs` (`update-initramfs -k all -c -t` with `zstd`), configures GRUB (`console=tty0 console=ttyS0,115200n8`), and installs GRUB offline (`grub-install --target=i386-pc` for BIOS or `--target=x86_64-efi` with `bootx64.efi` fallback for UEFI).

## Live cleanup and installed login

During installation, Calamares purges live-only packages (`calamares`, `live-boot`, `live-boot-initramfs-tools`, `live-boot-doc`, `live-tools`, QML/Qt6 Quick/SVG plugins, `x11-xserver-utils`, `squashfs-tools`) while retaining permanent system, desktop, and graphics packages (`system.list.chroot`, `desktop.list.chroot`, `graphics.list.chroot`), including **Software**, **Software Updater**, `flatpak`, `mate-polkit`, `nftables`, `zram-tools`, and `gyos-screenshot`.

`/usr/local/libexec/gyos-postinstall` runs inside the target chroot (`shellprocess@gyos-cleanup`) to:

- Remove the live console autologin drop-ins on `tty1` and `ttyS0`.
- Rewrite `/etc/greetd/config.toml` without `[initial_session]`, leaving only the `gtkgreet` graphical greeter on VT7 (`/usr/local/bin/gyos-greeter`).
- Remove live polkit rules, installer desktop entry, icons, wrappers, `/etc/calamares`, and itself.

After rebooting without the live ISO, `greetd` starts `labwc -C /etc/greetd/labwc -S 'gtkgreet -l -s /etc/greetd/gtkgreet.css -c /usr/local/bin/gyos-session'` as `_greetd`. Logging in starts the personal GYos desktop session without opening an automatic terminal window.

## Known limitations

- Automated VM tests validate automatic **Erase disk** (`ext4`) under QEMU TCG for BIOS and UEFI. Manual partitioning, `btrfs`, `xfs`, LUKS encryption, dual-boot `os-prober` entries, Secure Boot, and physical hardware installations require separate testing.
- Calamares runs over XWayland (`QT_QPA_PLATFORM=xcb`) because `kpmcore` and root X11 authorization integrate directly there; native Wayland root execution is not used.
