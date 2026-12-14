#!/bin/sh
set -eu
export LC_ALL=C

test "$(id -un)" = gyos
for config in /etc/greetd/config.toml /etc/systemd/system/greetd.service.d/10-gyos-seat.conf; do
    test "$(stat -c '%U %a' "$config")" = 'root 644'
done
if ! systemctl is-active graphical.target || ! systemctl is-active display-manager.service; then
    systemctl status display-manager.service --no-pager --full || true
    test ! -f "$XDG_RUNTIME_DIR/gyos-labwc.log" || cat "$XDG_RUNTIME_DIR/gyos-labwc.log"
    exit 1
fi
seat_session=$(loginctl show-seat seat0 -p ActiveSession --value)
loginctl show-session "$seat_session" -p Name -p Seat -p VTNr -p Type -p Active
test "$(loginctl show-session "$seat_session" -p Name --value)" = gyos
test "$(loginctl show-session "$seat_session" -p Active --value)" = yes
test "$(loginctl show-session "$seat_session" -p Type --value)" = wayland
pgrep -a -u "$(id -u)" -x labwc
pgrep -a -u "$(id -u)" -x xfce4-terminal
test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"

scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
wayland-info > "$scratch/wayland"
grep -E "interface: '(wl_output|xdg_wm_base|zwlr_screencopy_manager_v1)'" "$scratch/wayland"
grep -q "interface: 'wl_output'" "$scratch/wayland"
grep -q "interface: 'xdg_wm_base'" "$scratch/wayland"

eglinfo -B -p wayland > "$scratch/egl"
cat "$scratch/egl"
grep -Eq '^EGL vendor string:.*Mesa' "$scratch/egl"

test -n "$DISPLAY"
xdpyinfo > "$scratch/x11"
sed -n '1,12p' "$scratch/x11"
pgrep -a -u "$(id -u)" -x Xwayland
glxinfo -B > "$scratch/glx"
cat "$scratch/glx"
grep -q '^OpenGL renderer string:' "$scratch/glx"

grim "$scratch/wayland.png"
test -s "$scratch/wayland.png"
# shellcheck source=/dev/null
. /etc/os-release
case "$VERSION_ID" in
    0.1.0|0.2.0) ;;
    0.3.0|0.4.0|0.5.0|0.6.0|0.7.0|0.8.0|0.9.0|1.0.0|1.0.1)
        pgrep -a -u "$(id -u)" -x gyos-shell
        grim -t ppm "$scratch/desktop.ppm"
        height=$(awk 'NR == 2 { print $2; exit }' "$scratch/desktop.ppm")
        for _attempt in $(seq 1 25); do
            grim -g "6,$((height - 4)) 1x1" -t ppm "$scratch/pixel"
            bar_pixel=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
            if [ "$bar_pixel" = '17 31 42' ]; then break; fi
            sleep 1
        done
        if [ "$bar_pixel" != '17 31 42' ]; then
            printf 'The taskbar did not render. Last pixel was %s.\n' "$bar_pixel" >&2
            exit 1
        fi
        gyos-shell --toggle-launcher
        for _attempt in $(seq 1 15); do
            grim -g "24,$((height - 150)) 1x1" -t ppm "$scratch/pixel"
            menu_pixel=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
            if [ "$menu_pixel" = '22 38 49' ]; then break; fi
            sleep 1
        done
        if [ "$menu_pixel" != '22 38 49' ]; then
            printf 'Start did not render. Last pixel was %s.\n' "$menu_pixel" >&2
            exit 1
        fi
        # Check the top border beneath Start, including any partial overlap.
        grim -g "24,$((height - 52)) 1x1" -t ppm "$scratch/pixel"
        if [ "$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)" != '45 69 86' ]; then
            echo 'The top edge of the taskbar is missing or covered by Start.' >&2
            exit 1
        fi
        grim "$scratch/start.png"
        gyos-shell --toggle-launcher
        test -s "$scratch/start.png"
        if cmp -s "$scratch/wayland.png" "$scratch/start.png"; then
            echo 'Start did not change the compositor output.' >&2
            exit 1
        fi
        mv "$scratch/start.png" "$scratch/wayland.png"
        ;;
    *)
        pgrep -a -u "$(id -u)" -x gyos-shell
        grim -t ppm "$scratch/desktop.ppm"
        width=$(awk 'NR == 2 { print $1; exit }' "$scratch/desktop.ppm")
        height=$(awk 'NR == 2 { print $2; exit }' "$scratch/desktop.ppm")
        for _attempt in $(seq 1 25); do
            grim -g "6,$((height - 4)) 1x1" -t ppm "$scratch/pixel"
            bar_pixel=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
            # shellcheck disable=SC2086
            set -- $bar_pixel
            if [ "$#" -eq 3 ] && [ "$1" -le 25 ] && [ "$2" -le 25 ] && [ "$3" -le 25 ]; then break; fi
            sleep 1
        done
        # shellcheck disable=SC2086
        set -- $bar_pixel
        if [ "$#" -ne 3 ] || [ "$1" -gt 25 ] || [ "$2" -gt 25 ] || [ "$3" -gt 25 ]; then
            printf 'The Vercel dark taskbar did not render. Last pixel was %s.\n' "$bar_pixel" >&2
            exit 1
        fi
        grim -g "$((width / 2)),$((height - 150)) 1x1" -t ppm "$scratch/pixel"
        base_menu=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
        gyos-shell --toggle-launcher
        menu_pixel=''
        for _attempt in $(seq 1 15); do
            grim -g "$((width / 2)),$((height - 150)) 1x1" -t ppm "$scratch/pixel"
            menu_pixel=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
            # shellcheck disable=SC2086
            set -- $menu_pixel
            if [ "$#" -eq 3 ] && [ "$menu_pixel" != "$base_menu" ] && [ "$1" -le 35 ] && [ "$2" -le 35 ] && [ "$3" -le 35 ]; then
                break
            fi
            sleep 1
        done
        # shellcheck disable=SC2086
        set -- $menu_pixel
        if [ "$#" -ne 3 ] || [ "$menu_pixel" = "$base_menu" ] || [ "$1" -gt 35 ] || [ "$2" -gt 35 ] || [ "$3" -gt 35 ]; then
            printf 'Centered Start did not render. Last pixel was %s (base %s).\n' "$menu_pixel" "$base_menu" >&2
            exit 1
        fi
        grim "$scratch/start.png"
        gyos-shell --toggle-launcher
        test -s "$scratch/start.png"
        if cmp -s "$scratch/wayland.png" "$scratch/start.png"; then
            echo 'Start did not change the compositor output.' >&2
            exit 1
        fi
        mv "$scratch/start.png" "$scratch/wayland.png"
        ;;
esac
case "$VERSION_ID" in
    0.1.0|0.2.0|0.3.0) ;;
    0.4.0|0.5.0|0.6.0|0.7.0|0.8.0|0.9.0|1.0.0|1.0.1)
        systemctl --user is-active pipewire.service
        systemctl --user is-active wireplumber.service
        wpctl status
        for _attempt in $(seq 1 25); do
            items=$(busctl --user get-property org.kde.StatusNotifierWatcher /StatusNotifierWatcher org.kde.StatusNotifierWatcher RegisteredStatusNotifierItems || true)
            case "$items" in "as "[1-9]*) break ;; esac
            sleep 1
        done
        echo "Tray registration: $items"
        case "$items" in "as "[1-9]*) ;; *) exit 1 ;; esac
        pgrep -a -u "$(id -u)" -x pasystray
        export LC_ALL=C.UTF-8
        swaync-client -C
        swaync-client -dn
        test "$(swaync-client -D)" = true
        notify-send -a "GYos" "Desktop check" "Notifications are working."
        sleep 1
        test "$(swaync-client -c)" -ge 1
        gyos-shell --toggle-notifications
        sleep 2
        timeout 4 swaync-client -s | head -n 1 > "$scratch/notification-state"
        cat "$scratch/notification-state"
        grep -Eq '"visible"[[:space:]]*:[[:space:]]*true' "$scratch/notification-state"
        width=$(awk 'NR == 2 { print $1; exit }' "$scratch/desktop.ppm")
        grim -g "$((width - 412)),$((height - 580)) 412x580" "$scratch/notifications.png"
        printf '\nGYOS_NOTIFICATIONS_BEGIN\n'
        base64 "$scratch/notifications.png"
        printf 'GYOS_NOTIFICATIONS_END\n'
        swaync-client -cp
        swaync-client -C
        swaync-client -df
        test "$(swaync-client -D)" = false
        for _attempt in $(seq 1 10); do
            remaining=$(swaync-client -c)
            echo "Notifications remaining: $remaining"
            if [ "$remaining" -eq 0 ]; then break; fi
            sleep 1
        done
        test "$remaining" -eq 0
        echo 'Notification delivery, history, clearing and Do Not Disturb passed.'
        for panel in calendar controls; do
            gyos-shell "--toggle-$panel"
            for _attempt in $(seq 1 15); do
                grim -g "$((width - 20)),$((height - 110)) 1x1" -t ppm "$scratch/pixel"
                color=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
                if [ "$color" = '22 38 49' ]; then break; fi
                sleep 1
            done
            echo "$panel panel color $color"
            test "$color" = '22 38 49'
            sleep 1
            grim "$scratch/$panel.png"
            gyos-shell "--toggle-$panel"
            sleep 1
        done
        ! cmp -s "$scratch/calendar.png" "$scratch/controls.png" || exit 1
        mv "$scratch/controls.png" "$scratch/wayland.png"
        ;;
    *)
        systemctl --user is-active pipewire.service
        systemctl --user is-active wireplumber.service
        wpctl status
        pactl info >/dev/null
        wlr-randr >/dev/null
        for bin in thunar mousepad pavucontrol wlr-randr swaylock lsusb lspci; do
            command -v "$bin" >/dev/null
        done
        test -r /usr/share/themes/GYos-Dark/openbox-3/themerc
        for _attempt in $(seq 1 25); do
            host_ok=$(busctl --user get-property org.kde.StatusNotifierWatcher /StatusNotifierWatcher org.kde.StatusNotifierWatcher IsStatusNotifierHostRegistered || true)
            if [ "$host_ok" = 'b true' ]; then break; fi
            sleep 1
        done
        test "$host_ok" = 'b true'
        export LC_ALL=C.UTF-8
        swaync-client -C
        swaync-client -dn
        test "$(swaync-client -D)" = true
        notify-send -a "GYos" "Desktop check" "Notifications are working."
        sleep 1
        test "$(swaync-client -c)" -ge 1
        gyos-shell --toggle-notifications
        sleep 2
        timeout 4 swaync-client -s | head -n 1 > "$scratch/notification-state"
        cat "$scratch/notification-state"
        grep -Eq '"visible"[[:space:]]*:[[:space:]]*true' "$scratch/notification-state"
        width=$(awk 'NR == 2 { print $1; exit }' "$scratch/desktop.ppm")
        grim -g "$((width - 412)),$((height - 580)) 412x580" "$scratch/notifications.png"
        printf '\nGYOS_NOTIFICATIONS_BEGIN\n'
        base64 "$scratch/notifications.png"
        printf 'GYOS_NOTIFICATIONS_END\n'
        swaync-client -cp
        swaync-client -C
        swaync-client -df
        test "$(swaync-client -D)" = false
        for _attempt in $(seq 1 10); do
            remaining=$(swaync-client -c)
            echo "Notifications remaining: $remaining"
            if [ "$remaining" -eq 0 ]; then break; fi
            sleep 1
        done
        test "$remaining" -eq 0
        echo 'Notification delivery, history, clearing and Do Not Disturb passed.'
        for panel in volume calendar controls; do
            grim -g "$((width - 20)),$((height - 110)) 1x1" -t ppm "$scratch/pixel"
            base=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
            gyos-shell "--toggle-$panel"
            color=''
            for _attempt in $(seq 1 15); do
                grim -g "$((width - 20)),$((height - 110)) 1x1" -t ppm "$scratch/pixel"
                color=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
                if [ -n "$color" ] && [ "$color" != "$base" ]; then break; fi
                sleep 1
            done
            echo "$panel panel color $color (base $base)"
            test "$color" != "$base"
            sleep 1
            grim "$scratch/$panel.png"
            gyos-shell "--toggle-$panel"
            sleep 1
        done
        ! cmp -s "$scratch/volume.png" "$scratch/calendar.png" || exit 1
        ! cmp -s "$scratch/calendar.png" "$scratch/controls.png" || exit 1
        mv "$scratch/controls.png" "$scratch/wayland.png"
        ;;
esac
case "$VERSION_ID" in
    0.1.0|0.2.0|0.3.0|0.4.0) ;;
    0.5.0|0.6.0|0.7.0|0.8.0|0.9.0|1.0.0|1.0.1)
        for app in settings files monitor editor photos; do
            test -r "/usr/share/applications/org.gyos.$app.desktop"
        done
        gsettings set org.gyos.Desktop clock-12h true
        test "$(gsettings get org.gyos.Desktop clock-12h)" = true
        gsettings reset org.gyos.Desktop clock-12h
        gyos-apps settings </dev/null >"$scratch/settings.log" 2>&1 &
        pid=$!
        offset=410
        if [ "$VERSION_ID" = 0.5.0 ]; then offset=300; fi
        app_x=$((width / 2 + offset))
        app_y=$((height / 2 + 160))
        for _attempt in $(seq 1 40); do
            if ! kill -0 "$pid" 2>/dev/null; then cat "$scratch/settings.log"; exit 1; fi
            grim -g "$app_x,$app_y 1x1" -t ppm "$scratch/pixel"
            color=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
            if [ "$color" = '16 30 42' ]; then break; fi
            sleep 1
        done
        cat "$scratch/settings.log"
        echo "Settings background $color"
        test "$color" = '16 30 42'
        grim "$scratch/wayland.png"
        if [ "$VERSION_ID" != 0.5.0 ]; then
            check_theme() {
                for _attempt in $(seq 1 20); do
                    grim -g "$app_x,$app_y 1x1" -t ppm "$scratch/pixel"
                    app_color=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
                    grim -g "6,$((height - 4)) 1x1" -t ppm "$scratch/pixel"
                    bar_color=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
                    if [ "$app_color" = "$1" ] && [ "$bar_color" = "$2" ]; then return 0; fi
                    sleep 1
                done
                echo "Unexpected theme colors $app_color / $bar_color"
                return 1
            }
            gsettings set org.gyos.Desktop appearance light
            check_theme '242 246 250' '231 239 246'
            gsettings set org.gyos.Desktop high-contrast true
            check_theme '255 255 255' '255 255 255'
            gsettings reset org.gyos.Desktop high-contrast
            gsettings reset org.gyos.Desktop appearance
            check_theme '16 30 42' '17 31 42'
            echo 'Live appearance and high contrast passed in Settings and taskbar.'
        fi
        kill "$pid"
        wait "$pid" || true
        ;;
    *)
        for app in settings files monitor editor photos terminal; do
            test -r "/usr/share/applications/org.gyos.$app.desktop"
        done
        gsettings set org.gyos.Desktop clock-12h true
        test "$(gsettings get org.gyos.Desktop clock-12h)" = true
        gsettings reset org.gyos.Desktop clock-12h
        gyos-apps settings </dev/null >"$scratch/settings.log" 2>&1 &
        pid=$!
        app_x=$((width / 2 + 200))
        app_y=$((height / 2 + 160))
        for _attempt in $(seq 1 40); do
            if ! kill -0 "$pid" 2>/dev/null; then cat "$scratch/settings.log"; exit 1; fi
            grim -g "$app_x,$app_y 1x1" -t ppm "$scratch/pixel"
            color=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
            if [ "$color" = '10 10 10' ]; then break; fi
            sleep 1
        done
        cat "$scratch/settings.log"
        echo "Settings background $color"
        test "$color" = '10 10 10'
        grim "$scratch/wayland.png"
        check_theme_vercel() {
            expected_app=$1
            mode_band=$2
            for _attempt in $(seq 1 20); do
                grim -g "$app_x,$app_y 1x1" -t ppm "$scratch/pixel"
                app_color=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
                grim -g "6,$((height - 4)) 1x1" -t ppm "$scratch/pixel"
                bar_color=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
                # shellcheck disable=SC2086
                set -- $bar_color
                if [ "$app_color" = "$expected_app" ] && [ "$#" -eq 3 ]; then
                    if [ "$mode_band" = dark ] && [ "$1" -le 25 ]; then return 0; fi
                    if [ "$mode_band" = light ] && [ "$1" -ge 215 ]; then return 0; fi
                fi
                sleep 1
            done
            echo "Unexpected theme colors $app_color / $bar_color"
            return 1
        }
        gsettings set org.gyos.Desktop appearance light
        check_theme_vercel '250 250 250' light
        gsettings set org.gyos.Desktop high-contrast true
        check_theme_vercel '255 255 255' light
        gsettings reset org.gyos.Desktop high-contrast
        gsettings reset org.gyos.Desktop appearance
        check_theme_vercel '10 10 10' dark
        echo 'Live appearance and high contrast passed in Settings and taskbar.'
        kill "$pid"
        wait "$pid" || true
        ;;
esac
case "$VERSION_ID" in
    0.1.0|0.2.0|0.3.0|0.4.0|0.5.0|0.6.0) ;;
    *)
        test -r /usr/share/applications/org.gyos.installer.desktop
        test -x /usr/local/bin/gyos-installer
        test -x /usr/local/libexec/gyos-calamares
        test -x /usr/local/libexec/gyos-postinstall
        test -x /usr/local/bin/gyos-greeter
        test -r /etc/greetd/gtkgreet.css
        test -r /etc/calamares/settings.conf
        test -r /etc/calamares/branding/gyos/branding.desc

        /usr/local/bin/gyos-installer </dev/null >"$scratch/installer.log" 2>&1 &
        inst_pid=$!
        cal_mapped=0
        for _attempt in $(seq 1 90); do
            if pgrep -x calamares >/dev/null 2>&1 && xwininfo -root -tree 2>/dev/null | grep -iE 'calamares|install gyos' | grep -qE '[0-9]{3,}x[0-9]{3,}'; then
                cal_mapped=1
                break
            fi
            if ! kill -0 "$inst_pid" 2>/dev/null; then
                cat "$scratch/installer.log"
                exit 1
            fi
            sleep 1
        done
        if [ "$cal_mapped" -ne 1 ]; then
            cat "$scratch/installer.log"
            xwininfo -root -tree || true
            echo 'Calamares did not map an X11 window.' >&2
            exit 1
        fi
        sleep 6
        xwininfo -root -tree | grep -iE 'calamares|install gyos'
        grim "$scratch/installer.png"
        test -s "$scratch/installer.png"
        printf '\nGYOS_INSTALLER_BEGIN\n'
        base64 "$scratch/installer.png"
        printf 'GYOS_INSTALLER_END\n'
        wid=$(xwininfo -root -tree | awk 'tolower($0) ~ /(calamares|install gyos)/ && $0 ~ /[0-9]{3,}x[0-9]{3,}/ { print $1; exit }')
        if [ -n "$wid" ]; then
            xkill -id "$wid" >/dev/null 2>&1 || true
        fi
        for _attempt in $(seq 1 15); do
            if ! pgrep -x calamares >/dev/null 2>&1; then break; fi
            sleep 1
        done
        wait "$inst_pid" 2>/dev/null || true
        echo 'Calamares launch and rendering check passed.'
        ;;
esac
case "$VERSION_ID" in
    0.1.0|0.2.0|0.3.0|0.4.0|0.5.0|0.6.0|0.7.0) ;;
    *)
        for app in software updates; do
            test -r "/usr/share/applications/org.gyos.$app.desktop"
        done
        test -x /usr/local/libexec/gyos-pkg-helper
        test -r /usr/share/polkit-1/actions/org.gyos.software.policy
        test -r /etc/apt/apt.conf.d/20-gyos-updates
        test -r /etc/apt/preferences.d/10-gyos.pref
        flatpak --version
        pgrep -a -u "$(id -u)" -f polkit-mate-authentication-agent-1

        /usr/local/libexec/gyos-pkg-helper check-args install htop
        ! /usr/local/libexec/gyos-pkg-helper check-args install 'htop;rm -rf /'
        ! /usr/local/libexec/gyos-pkg-helper check-args remove gyos-shell
        ! /usr/local/libexec/gyos-pkg-helper check-args remove systemd
        /usr/local/libexec/gyos-pkg-helper check-args flatpak-install flathub org.mozilla.firefox
        ! /usr/local/libexec/gyos-pkg-helper check-args flatpak-install flathub '../bad'
        canvas_target='16 30 42'
        case "$VERSION_ID" in
            0.8.0|0.9.0|1.0.0|1.0.1) ;;
            1.1.0)
                canvas_target='10 10 10'
                /usr/local/libexec/gyos-pkg-helper check-args install-deb /tmp/example.deb
                ! /usr/local/libexec/gyos-pkg-helper check-args install-deb '../bad.deb'
                ! /usr/local/libexec/gyos-pkg-helper check-args remove thunar
                ;;
            *)
                canvas_target='10 10 10'
                test -r /etc/apt/sources.list.d/gyos.sources
                test -r /usr/share/keyrings/gyos-archive-keyring.gpg
                dpkg-query -W gyos-desktop
                /usr/local/libexec/gyos-pkg-helper check-args install-deb /tmp/example.deb
                ! /usr/local/libexec/gyos-pkg-helper check-args install-deb '../bad.deb'
                ! /usr/local/libexec/gyos-pkg-helper check-args remove thunar
                ! /usr/local/libexec/gyos-pkg-helper check-args remove gyos-desktop
                /usr/local/libexec/gyos-pkg-helper check-args set-channel stable
                /usr/local/libexec/gyos-pkg-helper check-args set-channel dev
                /usr/local/libexec/gyos-pkg-helper check-args set-channel local http://10.0.2.2:8088
                ! /usr/local/libexec/gyos-pkg-helper check-args set-channel local 'http://bad;rm'
                case "$VERSION_ID" in
                    1.2.0) ;;
                    *)
                        command -v gyos >/dev/null
                        gyos info
                        gyos keyboard de
                        grep -qx 'XKB_DEFAULT_LAYOUT=de' "$HOME/.config/labwc/environment"
                        gyos keyboard us
                        grep -qx 'XKB_DEFAULT_LAYOUT=us' "$HOME/.config/labwc/environment"
                        ;;
                esac
                ;;
        esac

        for pair in 'software 200 GYOS_SOFTWARE' 'updates 200 GYOS_UPDATES'; do
            # shellcheck disable=SC2086
            set -- $pair
            app=$1
            offset=$2
            marker=$3
            gyos-apps "$app" </dev/null >"$scratch/$app.log" 2>&1 &
            app_pid=$!
            app_x=$((width / 2 + offset))
            app_y=$((height / 2 + 160))
            if [ "$canvas_target" = '16 30 42' ]; then
                if [ "$app" = software ]; then app_x=$((width / 2 + 436)); else app_x=$((width / 2 + 396)); fi
            fi
            color=''
            for _attempt in $(seq 1 40); do
                if ! kill -0 "$app_pid" 2>/dev/null; then cat "$scratch/$app.log"; exit 1; fi
                grim -g "$app_x,$app_y 1x1" -t ppm "$scratch/pixel"
                color=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
                if [ "$color" = "$canvas_target" ]; then break; fi
                sleep 1
            done
            cat "$scratch/$app.log"
            echo "$app canvas color $color"
            test "$color" = "$canvas_target"
            sleep 3
            grim "$scratch/$app.png"
            test -s "$scratch/$app.png"
            printf '\n%s_BEGIN\n' "$marker"
            base64 "$scratch/$app.png"
            printf '%s_END\n' "$marker"
            kill "$app_pid"
            wait "$app_pid" || true
        done
        echo 'Software, Updates, polkit agent, Flatpak, and helper guards passed.'
        ;;
esac
case "$VERSION_ID" in
    0.1.0|0.2.0|0.3.0|0.4.0|0.5.0|0.6.0|0.7.0|0.8.0) ;;
    *)
        test -x /usr/local/bin/gyos-screenshot
        wl-copy --version
        command -v slurp
        test -r /usr/lib/x86_64-linux-gnu/gstreamer-1.0/libgstpipewire.so
        test -r /usr/lib/x86_64-linux-gnu/spa-0.2/bluez5/libspa-bluez5.so
        /usr/local/bin/gyos-screenshot full "$scratch/shot.png"
        test -s "$scratch/shot.png"
        test "$(head -c 8 "$scratch/shot.png" | od -An -tx1 | xargs)" = '89 50 4e 47 0d 0a 1a 0a'

        gyos-apps monitor </dev/null >"$scratch/monitor.log" 2>&1 &
        mon_pid=$!
        mon_x=$((width / 2 + 200))
        mon_y=$((height / 2 + 160))
        if [ "$canvas_target" = '16 30 42' ]; then mon_x=$((width / 2 + 386)); fi
        color=''
        for _attempt in $(seq 1 40); do
            if ! kill -0 "$mon_pid" 2>/dev/null; then cat "$scratch/monitor.log"; exit 1; fi
            grim -g "$mon_x,$mon_y 1x1" -t ppm "$scratch/pixel"
            color=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
            if [ "$color" = "$canvas_target" ]; then break; fi
            sleep 1
        done
        cat "$scratch/monitor.log"
        echo "monitor canvas color $color"
        test "$color" = "$canvas_target"
        sleep 2
        grim "$scratch/monitor.png"
        test -s "$scratch/monitor.png"
        printf '\nGYOS_MONITOR_BEGIN\n'
        base64 "$scratch/monitor.png"
        printf 'GYOS_MONITOR_END\n'
        kill "$mon_pid"
        wait "$mon_pid" || true

        if [ -x /usr/bin/gyos-greeter-ui ]; then
            grim -g "$((width / 2)),$((height / 2)) 1x1" -t ppm "$scratch/pixel"
            greet_base=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
            gyos-greeter-ui --preview </dev/null >"$scratch/greeter.log" 2>&1 &
            greet_pid=$!
            for _attempt in $(seq 1 25); do
                if ! kill -0 "$greet_pid" 2>/dev/null; then break; fi
                grim -g "$((width / 2)),$((height / 2)) 1x1" -t ppm "$scratch/pixel"
                gpixel=$(tail -c 3 "$scratch/pixel" | od -An -tu1 | xargs)
                if [ -n "$gpixel" ] && [ "$gpixel" != "$greet_base" ]; then break; fi
                sleep 1
            done
            sleep 1
            cat "$scratch/greeter.log"
            grim "$scratch/greeter-preview.png"
            test -s "$scratch/greeter-preview.png"
            printf '\nGYOS_GREETER_PREVIEW_BEGIN\n'
            base64 "$scratch/greeter-preview.png"
            printf 'GYOS_GREETER_PREVIEW_END\n'
            kill "$greet_pid" 2>/dev/null || true
            wait "$greet_pid" 2>/dev/null || true
        fi
        echo 'Screenshot utility, multimedia plugins, and System Monitor passed.'
        ;;
esac
printf '\nGYOS_FRAME_BEGIN\n'
base64 "$scratch/wayland.png"
printf 'GYOS_FRAME_END\n'
