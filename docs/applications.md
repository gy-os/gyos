# System applications

Open Start and type an application name or filter by category. Each GYos application runs as the current user. The live image keeps documents and preferences in a temporary overlay; an installed system persists files and preferences in your home directory. Use **Install GYos** (desktop icon or Start menu) in the live session to install to disk.

| Application | How to use it |
| --- | --- |
| Software (`gyos-apps software`) | Open from Start, **Settings -> System**, or double-click a `.deb` file in Files. Browse curated Debian Trixie apps, search APT and Flatpak catalogs, click **Install .deb…** to inspect and install local Debian packages, manage installed user packages (core system packages stay protected), inspect APT sources, or opt into Flathub. [Software and updates](software.md) |
| Software Updater (`gyos-apps updates`) | Open from Start, the Software toolbar, or **Settings -> System**. Refresh package lists, review Security vs System updates, and apply upgrades cleanly via polkit with a live activity log. [Software and updates](software.md) |
| Settings (`gyos-apps settings`) | Press Super+I or choose All settings from quick settings. Includes **Personalization**, **Display** (`wlr-randr` resolutions, refresh rates, scale, orientation persisted to `~/.config/gyos/display.sh`), **Sound** (`wpctl`/`pavucontrol`), **Devices & Hardware** (`lsusb`, `lspci`, `/proc/bus/input/devices`, `lsblk`), **Taskbar & Desktop**, **Accessibility**, **Applications**, **System**, and **About**. |
| Files (`thunar`) | Press Super+E. Full graphical file manager (`thunar`, `thunar-archive-plugin`, `gvfs`) with right-click context actions (*Open Terminal Here*), drag-and-drop, archive extraction, and double-click `.deb` routing to **Software**. |
| Text Editor (`mousepad`) | Open from Start or file manager. Graphical text and code editor with tabs, syntax highlighting, search/replace, and full context menus. |
| Terminal (`xfce4-terminal`) | Press Super+Return or open **Terminal** from Start / *Open Terminal Here*. Dark `#0a0a0a` theme with copy/paste right-click menu and isolated multi-window support (`--disable-server`). |
| Volume Mixer (`gyos-shell --toggle-volume` / `pavucontrol`) | Press Super+V or click the taskbar speaker icon for quick master/mic sliders, sink selection, and per-app PipeWire streams; click **Full Mixer** to launch `pavucontrol`. |
| Image Viewer (`gyos-apps photos`) | Open a local image, then choose Fit or Actual size. PNG, JPEG, BMP and GIF are registered. |
| System Monitor (`gyos-apps monitor`) | Press Ctrl+Shift+Escape. Performance shows CPU and memory use. Processes lists resident memory in KiB. Storage shows block devices and mount points. System Health shows boot timing, zRAM swap, firewall (`nftables`), kernel hardening sysctls, and Wayland/PipeWire status with a Copy report button. |
| `gyos` CLI (`/usr/local/bin/gyos`) | Terminal shortcut helper: `gyos keyboard <layout> [variant]` (live `XKB_DEFAULT_LAYOUT` + reload + persistent `/etc/default/keyboard`), `gyos shell [restart\|cairo\|gl]`, `gyos update [ui]`, `gyos channel <stable\|dev\|local> [url]`, `gyos install`, `gyos display [settings]`, `gyos logs`, `gyos info`, and `gyos help`. |
| Xarchiver | Open the archive manager from Start to create or extract archives. The live image includes ZIP and tar tools. |

Regular desktop applications run unprivileged; on installed systems, **Software** and **Software Updater** request elevation per operation through `pkexec` (`/usr/local/libexec/gyos-pkg-helper`) and the `mate-polkit` agent, while `sudo` in a terminal provides full shell administration. In the live session, only **Install GYos** runs elevated automatically via live polkit rules.
