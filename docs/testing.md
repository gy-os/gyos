# VM testing

`.\test.ps1 -Tcg` boots the same ISO in QEMU with BIOS and OVMF-UEFI in live mode. QEMU normally selects KVM if it can initialize it as the WSL user. `-Tcg` selects software CPU emulation and matches the release criteria. Use `-Firmware BIOS` or `-Firmware UEFI` for a single run and `-TimeoutSeconds` for the timeout per guest.

`.\test.ps1 -Mode Install -Tcg -TimeoutSeconds 1800` runs the full end-to-end installation and persistence suite against temporary 12 GiB project QCOW2 disks under `~/.cache/gyos/vm/` for BIOS and UEFI.

## Live verification

The QEMU live tests use the guest's serial login. They check the Debian kernel, the live overlay, systemd services, the PAM and logind session, system identity, firmware, DHCP, DNS, and APT. The APT check downloads signed indexes and the small `hello` package to a temporary directory. The test sends an ACPI power-button event through QMP and requires the kernel poweroff line and the QMP guest shutdown event.

The QEMU test directory under `.artifacts/tests/` contains a JSON report, serial logs, QMP logs, and captures per firmware. The APT check requires access to Debian's archives.

## Graphics and installer probe

QEMU uses a VirtIO display. The shared `tests/guest/graphics.sh` probe checks the active unprivileged labwc session, `xfce4-terminal`, Wayland output and `xdg-shell`, Mesa through Wayland EGL, XWayland and GLX, PipeWire/WirePlumber/`pactl`, `wlr-randr`, `StatusNotifierWatcher`, `GYos-Dark` theme, SwayNotificationCenter delivery/Do Not Disturb (`notifications.png`), Volume Mixer (`Super+V`), quick settings (`Super+A`), and calendar (`Super+C`) shortcuts, centered Start menu and desktop entries, live Dark/Light/High-Contrast switching in Settings and taskbar (`wayland.png`), launches `gyos-installer`, captures `installer.png`, closes it cleanly, in 0.8.0+ verifies `org.gyos.{software,updates}.desktop`, `flatpak`, `/etc/apt/` policy files, `polkit-mate-authentication-agent-1`, `gyos-pkg-helper check-args` security guards (including `install-deb` and protected package checks), and rendered **Software** (`software.png`) and **Software Updater** (`updates.png`) windows, and in 0.9.0+/1.1.0+ verifies `gyos-screenshot` PNG capture, `wl-copy`, `slurp`, GStreamer/PipeWire Bluetooth plugins, rendered **System Monitor** (`monitor.png`), and `gyos-greeter-ui --preview` (`greeter-preview.png`) alongside live `nftables`, kernel sysctl hardening, `zramswap`, and `systemd-analyze` / `free -m` checks in `vm.py`.

`.\test.ps1 -Backend VMware -Firmware UEFI` runs the same guest graphics and installer probe in a temporary VMware Workstation VM over a local serial named pipe and powers off the transient guest afterwards.

## End-to-end installation and persistence tests

`.\test.ps1 -Mode Install -Tcg -TimeoutSeconds 1800` executes three automated VM stages per firmware (`bios` and `uefi`):

1. **Stage 1 (Installation)**: Boots the live ISO with a fresh 12 GiB QCOW2 disk, launches Calamares (`gyos-installer -d`), steps through Welcome, Location, Keyboard, Partitions (Erase disk, `ext4`), Users (`gyostest`, hostname `gyos-vm`), and Summary via QMP `input-send-event`, waits for `completion: succeeded` and target unmount, captures `install-welcome.png`, `install-partitions.png`, `install-users.png`, `install-summary.png`, `install-finished.png`, and `stage1-calamares.log`, and shuts down cleanly via QMP `system_powerdown`.
2. **Stage 2 (First boot without ISO)**: Boots solely from the installed QCOW2 disk (no ISO attached), verifies serial login without autologin, `ext4` root, `/etc/fstab` UUIDs, absence of `/run/live/medium`, removal of `gyos`, `calamares`, `live-boot`, live autologin drop-ins, live polkit rule, `org.gyos.installer.desktop`, and `[initial_session]` in `/etc/greetd/config.toml`. Captures `greeter.png` via `_greetd`'s Wayland session, logs into `gyos-greeter-ui` (password directly focused for the first user) via QMP, verifies `labwc`/`gyos-shell`/`swaync`/`xfce4-terminal` and desktop entries (`installed-desktop.png`), checks `sudo`, updates APT and downloads `hello`, writes a persistent file (`~/gyos-persist.txt`) and GSettings (`appearance=light`, `clock-12h=true`), and shuts down cleanly.
3. **Stage 3 (Second boot persistence check)**: Reboots from the same QCOW2 disk without ISO, logs into `gyos-greeter-ui` graphically, confirms `~/gyos-persist.txt`, `appearance='light'`, and `clock-12h=true` survived reboot (`installed-persisted.png`), and shuts down cleanly.

## Interactive runs

```powershell
.\run.ps1 -Backend Qemu
.\run.ps1 -Backend Qemu -Headless -Firmware BIOS -DiskGiB 12
.\run.ps1 -Backend VMware -Firmware UEFI
.\run.ps1 -Backend VMware -Headless -DiskGiB 12
```

Automatic selection prefers QEMU in WSL and uses VMware if QEMU is unavailable. QEMU's graphical output requires WSLg and QEMU's GTK display module. In headless mode, the terminal shows the serial console (`Ctrl+A` then `C` opens the QEMU monitor). VMware VMDKs and QEMU QCOW2s are strictly project-local virtual disks.

The automated OVMF tests use classic UEFI. Physical hardware, Secure Boot, manual partitioning, LUKS, `btrfs`, and `xfs` require separate validation.

[QEMU system emulation](https://www.qemu.org/docs/master/system/) · [QMP reference](https://www.qemu.org/docs/master/interop/qemu-qmp-ref.html)
