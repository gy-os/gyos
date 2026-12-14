# Software and updates

GYos 0.8.0 provides native GTK4 **Software** and **Software Updater** applications built inside `gyos-apps` on top of Debian Trixie APT, Flatpak, XDG Desktop Portals, and polkit. No separate root GUI process, browser runtime, or telemetry service is used.

## Live package activity in 1.3.1

Software and Software Updater show the current operation, elapsed time and a live log. APT percentages refer to the current download or package phase. The bar pulses when the tool supplies no percentage. A finished download may be followed by unpacking and configuration. Wait for the process to finish before restarting.

The window stays open during an operation. Expand **Activity log** for details or use **Copy log** to copy recent output. The log retains up to 1,200 lines and resets on the next operation. Check for local file names or private repository addresses before sharing it. A failure keeps the log open and displays the cause, exit status when available and a recovery suggestion. A failed refresh marks cached results as potentially incomplete.

## Upgrading from 1.2.1

Select **Stable (GitHub Pages)** in **Software Updater**, click **Check for updates** and use **Install updates**. This applies all pending system updates. The dedicated **Update GYos** action and `gyos update` in 1.2.1 pass an unsupported option to APT. To update just the GYos packages on that version, run:

```sh
sudo apt update && sudo apt install --only-upgrade gyos-desktop gyos-shell
```

Save your work and restart from Start. The command above can go directly to the latest Stable packages. On 1.2.2 or later you can use **Update GYos** and **Restart now**. Live progress appears when you next launch the updated apps. The update installs desktop files and binaries through APT. Changes to live boot media and installer-only files require a future ISO.

Software refreshes missing or stale package lists on demand for catalog installations. The catalog installs Debian's `firefox-esr`. After refreshing Stable, `sudo apt install firefox` also works through the optional `gyos-firefox-esr` provider. Browser updates come from Debian. Hover over an installation failure to read the full output.

## Applications

### Software (`org.gyos.software.desktop`)

Open **Software** from Start or from **Settings -> System -> Software**. It offers three views:

- **Browse**: Displays a curated catalog of Debian Trixie applications across categories (`All`, `Internet`, `Productivity`, `Graphics & Media`, `Development`, `Utilities`), lets you click **Install .deb…** or open local `.deb` packages directly from Files (`application/vnd.debian.binary-package`) to inspect `Package`, `Version`, `Architecture`, and `Description` via `dpkg-deb --show`, and performs live `apt-cache search` (and `flatpak search` when Flatpak remotes are enabled). Curated items can be browsed offline; refreshing the index fetches current package lists.
- **Installed**: Lists user-selected APT packages (`apt-mark showmanual` + `dpkg-query`) and installed system Flatpak applications (`flatpak list --system --app`). Non-protected entries can be removed directly, while core desktop and system packages (such as `gyos-shell`, `systemd`, `apt`, `dpkg`, `labwc`, `greetd`, `grub*`, and `linux-image-*`) are marked **Protected** and cannot be removed from the GUI.
- **Sources**: Reads `/etc/apt/sources.list` and `/etc/apt/sources.list.d/*.list`/`.sources` (classic and deb822 formats), displays repository URIs, suites, components, and keyring signatures, and lists configured Flatpak remotes. Flathub is **opt-in and disabled by default** so no third-party repository is queried unless the user clicks **Enable Flathub (Flatpak)**.

### Software Updater (`org.gyos.updates.desktop`)

Open **Software Updater** from Start, from the **Software** toolbar, or from **Settings -> System -> Software Updater**:

- Checks pending Debian APT upgrades via `apt-get -s --with-new-pkgs` and Flatpak updates when remotes exist.
- Prioritizes **GYos System Updates** (`gyos-shell`, `gyos-desktop`) with a dedicated **Update GYos** action (`pkexec gyos-pkg-helper upgrade-gyos`) ahead of Debian **Security updates** (`trixie-security`) and general **System and application updates**.
- Includes a **GYos update channel** selector supporting **Stable (GitHub Pages)** (`trixie` at `https://gy-os.github.io/gyos`), **Dev (GitHub Pages)** (`trixie-dev`), and **Local Dev Server** (`http://10.0.2.2:8088` or custom local HTTP URL).
- Displays the active channel, last `/var/lib/apt/lists` refresh timestamp, and reboot notice when `/var/run/reboot-required` is present, streaming command output into the activity log.
- In the live session (`/run/live/medium`), an informational banner reminds the user that changes stay in RAM until reboot.

## Package sources, APT policy, and repository tooling

- `/etc/apt/apt.conf.d/20-gyos-updates`: Configures `Acquire::Retries "3"`, disables translation downloads (`Acquire::Languages "none"`), defaults to `--no-install-recommends` (`APT::Install-Recommends "false"`), and sets non-interactive conffile preservation (`--force-confdef`, `--force-confold`).
- `/etc/apt/preferences.d/10-gyos.pref`: Keeps Debian `stable`, `stable-updates`, and `stable-security` at priority `500`, and pins any configured `o=GYos` repository at `600`.
- `/etc/apt/sources.list.d/gyos.sources` + `/usr/share/keyrings/gyos-archive-keyring.gpg`: Points installed and live systems to `https://gy-os.github.io/gyos` (`Suites: trixie` by default, GPG-verified).
- `scripts/linux/build-desktop.sh`: Packages permanent GYos system defaults, policies, themes, session wrappers, and keyring into `gyos-desktop` (`Depends: gyos-shell (= <version>)`).
- `scripts/linux/build-repo.sh`: Generates the multi-suite GPG-signed APT repository tree (`pool/trixie/` and `pool/trixie-dev/`, `Packages{,.gz}`, `Release`, `Release.gpg`, `InRelease`, `.nojekyll`, `index.html`).
- `scripts/linux/promote-dev.sh`, `dev-update.ps1`, `promote.ps1`, `scripts/Publish-Repo.ps1`: Automates rapid `X.Y.Z~dev.N` local/dev testing, `< 1s` zero-rebuild promotion to Stable, and publishing `gh-pages` to `https://github.com/gy-os/gyos`.

## Privilege separation and security model

GUI applications run unprivileged as the desktop user. Privileged package mutations go through `pkexec /usr/local/libexec/gyos-pkg-helper` authorized by `/usr/share/polkit-1/actions/org.gyos.software.policy` (`org.gyos.software.manage`, `allow_active=auth_admin_keep`). `/etc/xdg/labwc/autostart` starts `/usr/libexec/polkit-mate-authentication-agent-1` (`mate-polkit`) so administrative actions present a graphical authentication prompt on installed systems.

`/usr/local/libexec/gyos-pkg-helper` rejects arbitrary shell flags or malformed identifiers before checking `id -u == 0`:

- Only allowlisted subcommands (`refresh`, `install`, `install-deb`, `remove`, `upgrade`, `upgrade-gyos`, `set-channel`, `flatpak-add-flathub`, `flatpak-remove-remote`, `flatpak-install`, `flatpak-remove`, and `check-args` for dry validation) are accepted.
- APT package names must match `^[a-z0-9][a-z0-9+.-]{1,127}$`; local `.deb` paths passed to `install-deb` must be absolute `*.deb` paths free of traversal or unsafe characters; `set-channel` restricts URLs to validated `http://` or `https://` targets free of traversal (`..`) and shell metacharacters; protected system packages (including `gyos-shell`, `gyos-desktop`, `thunar`, `xfce4-terminal`, `wlr-randr`, and `swaylock`) cannot be passed to `remove`.
- Flatpak remote names must match `^[a-z0-9][a-z0-9_-]{0,63}$` and Flatpak application IDs must match `^[A-Za-z0-9_-]+(\.[A-Za-z0-9_-]+){2,}$`.
