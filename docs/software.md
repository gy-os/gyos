# Software and updates

GYos 0.8.0 provides native GTK4 **Software** and **Software Updater** applications built inside `gyos-apps` on top of Debian Trixie APT, Flatpak, XDG Desktop Portals, and polkit. No separate root GUI process, browser runtime, or telemetry service is used.

## Applications

### Software (`org.gyos.software.desktop`)

Open **Software** from Start or from **Settings -> System -> Software**. It offers three views:

- **Browse**: Displays a curated catalog of Debian Trixie applications across categories (`All`, `Internet`, `Productivity`, `Graphics & Media`, `Development`, `Utilities`), lets you click **Install .deb…** or open local `.deb` packages directly from Files (`application/vnd.debian.binary-package`) to inspect `Package`, `Version`, `Architecture`, and `Description` via `dpkg-deb --show`, and performs live `apt-cache search` (and `flatpak search` when Flatpak remotes are enabled). Curated items can be browsed offline; refreshing the index fetches current package lists.
- **Installed**: Lists user-selected APT packages (`apt-mark showmanual` + `dpkg-query`) and installed system Flatpak applications (`flatpak list --system --app`). Non-protected entries can be removed directly, while core desktop and system packages (such as `gyos-shell`, `systemd`, `apt`, `dpkg`, `labwc`, `greetd`, `grub*`, and `linux-image-*`) are marked **Protected** and cannot be removed from the GUI.
- **Sources**: Reads `/etc/apt/sources.list` and `/etc/apt/sources.list.d/*.list`/`.sources` (classic and deb822 formats), displays repository URIs, suites, components, and keyring signatures, and lists configured Flatpak remotes. Flathub is **opt-in and disabled by default** so no third-party repository is queried unless the user clicks **Enable Flathub (Flatpak)**.

### Software Updater (`org.gyos.updates.desktop`)

Open **Software Updater** from Start, from the **Software** toolbar, or from **Settings -> System -> Software Updater**:

- Checks pending Debian APT upgrades via `apt-get -s upgrade` and Flatpak updates when remotes exist.
- Separates **Security updates** (`trixie-security` / `Debian-Security`) from general **System and application updates**.
- Displays the timestamp of the last `/var/lib/apt/lists` refresh, shows a reboot notice when `/var/run/reboot-required` is present, and streams command output into an activity log with a live progress bar during `refresh` and `upgrade`.
- In the live session (`/run/live/medium`), an informational banner reminds the user that changes stay in RAM until reboot.

## Package sources, APT policy, and repository tooling

- `/etc/apt/apt.conf.d/20-gyos-updates`: Configures `Acquire::Retries "3"`, disables translation downloads (`Acquire::Languages "none"`), defaults to `--no-install-recommends` (`APT::Install-Recommends "false"`), and sets non-interactive conffile preservation (`--force-confdef`, `--force-confold`).
- `/etc/apt/preferences.d/10-gyos.pref`: Keeps Debian `stable`, `stable-updates`, and `stable-security` at priority `500`, and pins any configured `o=GYos` repository at `600`.
- `scripts/linux/build-repo.sh`: Generates a standard APT repository tree (`pool/main/g/gyos-shell/`, `dists/trixie/main/binary-amd64/Packages{,.gz}`, `dists/trixie/Release`, plus optional GPG `Release.gpg`/`InRelease` signatures when `GYOS_REPO_GPG_KEY` is set) using `apt-ftparchive` from `apt-utils`.

## Privilege separation and security model

GUI applications run unprivileged as the desktop user. Privileged package mutations go through `pkexec /usr/local/libexec/gyos-pkg-helper` authorized by `/usr/share/polkit-1/actions/org.gyos.software.policy` (`org.gyos.software.manage`, `allow_active=auth_admin_keep`). `/etc/xdg/labwc/autostart` starts `/usr/libexec/polkit-mate-authentication-agent-1` (`mate-polkit`) so administrative actions present a graphical authentication prompt on installed systems.

`/usr/local/libexec/gyos-pkg-helper` rejects arbitrary shell flags or malformed identifiers before checking `id -u == 0`:

- Only allowlisted subcommands (`refresh`, `install`, `install-deb`, `remove`, `upgrade`, `flatpak-add-flathub`, `flatpak-remove-remote`, `flatpak-install`, `flatpak-remove`, and `check-args` for dry validation) are accepted.
- APT package names must match `^[a-z0-9][a-z0-9+.-]{1,127}$`; local `.deb` paths passed to `install-deb` must be absolute `*.deb` paths free of traversal or unsafe characters; protected system packages (including `thunar`, `xfce4-terminal`, `wlr-randr`, and `swaylock`) cannot be passed to `remove`.
- Flatpak remote names must match `^[a-z0-9][a-z0-9_-]{0,63}$` and Flatpak application IDs must match `^[A-Za-z0-9_-]+(\.[A-Za-z0-9_-]+){2,}$`.
