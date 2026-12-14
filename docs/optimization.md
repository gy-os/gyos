# Optimization and security

GYos 0.9.0 hardens system defaults, optimizes memory and service timings, completes the desktop multimedia/screenshot workflow, and adds read-only diagnostics inside **System Monitor**.

## Security baseline

- **Stateful firewall (`/etc/nftables.conf`, `nftables.service`)**: Uses `table inet filter` with default-drop `input` and `forward` chains and permissive `output`, accepting loopback, `established,related` return traffic, ICMP/ICMPv6 diagnostics, DHCPv6 (`udp/546`), and mDNS (`udp/5353`) while dropping invalid conntrack packets.
- **Sysctl hardening (`/etc/sysctl.d/90-gyos-hardening.conf`)**: Restricts kernel pointer/dmesg exposure (`kernel.kptr_restrict = 2`, `kernel.dmesg_restrict = 1`), disables unprivileged eBPF (`kernel.unprivileged_bpf_disabled = 1`), restricts `ptrace` (`kernel.yama.ptrace_scope = 1`), enables protected hardlinks/symlinks/FIFOs/regular files, and hardens IPv4/IPv6 against source routing, ICMP redirects, and SYN floods while preserving reverse-path filtering (`rp_filter = 1`).
- **Package protection**: `nftables` and `zram-tools` are protected against accidental removal in both `gyos-pkg-helper` and **Software**.

## Performance and storage tuning

- **Compressed RAM swap (`/etc/default/zramswap`, `zram-tools`)**: Creates a `zstd`-compressed `/dev/zram0` swap device sized to 50% of physical RAM (`PRIORITY=100`), paired with `vm.swappiness = 100` and `vm.vfs_cache_pressure = 75` to keep responsive memory headroom on 2–4 GiB virtual and physical machines.
- **Release binary optimization (`Cargo.toml`)**: Compiles `gyos-shell` and `gyos-apps` with `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`, and stripped symbols.
- **Bounded logs & fast service timeouts**: Caps systemd journal usage (`SystemMaxUse=128M`, `RuntimeMaxUse=64M`, `Compress=yes` in `/etc/systemd/journald.conf.d/20-gyos.conf`) and trims shutdown/startup stalls (`DefaultTimeoutStartSec=30s`, `DefaultTimeoutStopSec=15s` in `/etc/systemd/system.conf.d/20-gyos-timeouts.conf`).
- **Weekly SSD TRIM**: Enables `fstrim.timer` in `0900-foundation.hook.chroot` for installed SSD/NVMe deployments.

## Multimedia and desktop screenshots

- **Multimedia stack**: Adds `gstreamer1.0-plugins-base`, `gstreamer1.0-plugins-good`, `gstreamer1.0-pipewire`, `libspa-0.2-bluetooth`, and `mesa-va-drivers` to provide GStreamer/PipeWire media routing, Bluetooth A2DP/HFP audio support, and Mesa VA-API hardware decode acceleration where supported.
- **Screenshots (`/usr/local/bin/gyos-screenshot`)**: Press `Print` for a full-screen PNG capture (`grim`) or `Shift+Print` for region selection (`slurp`), saving to `~/Pictures/Screenshots/`, copying the PNG to the Wayland clipboard via `wl-copy`, and posting a desktop notification (`notify-send`).

## System Health diagnostics

Open **System Monitor** (`Ctrl+Shift+Escape`) and switch to **System Health** to inspect boot timing (`systemd-analyze`), RAM/zRAM (`free -h`, `/usr/sbin/swapon`), firewall and kernel sysctl status (`nftables.service`, `/proc/sys/*`), and Wayland/PipeWire session status, or copy the report directly to the clipboard with **Copy report**.
