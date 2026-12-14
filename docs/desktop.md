# Desktop interaction

GYos uses Windows as the reference for desktop interaction. A user familiar with Windows should be able to launch an app, switch windows, and arrange the desktop without learning a new workflow. Since **GYos 1.1.0**, the desktop uses a Vercel-inspired monochrome dark aesthetic (`#0a0a0a` canvas and bar, `#111111` translucent surfaces, `#262626`/`#27272a` 1 px borders, `#fafafa` ink) paired with dark `GYos-Dark` window decorations (`minimize`, `maximize`, `close`) across both native GTK4 windows and third-party apps.

| Interaction | GYos convention |
| --- | --- |
| Open Start | Click the **G** logo button on the taskbar or press the Super key. |
| Find and organize apps | Type in Start to filter installed apps, click category pills (`All`, `System`, `Utilities`, `Internet`, `Graphics`, `Development`, `Audio & Video`), or right-click an app for *Open*, *Pin/Unpin from taskbar*, and *Add to Desktop*. |
| Power actions | Use **Lock**, **Log out**, **Restart**, or **Shut down** in the Start menu footer. |
| Switch windows | Click an icon in the centered (or left-aligned) taskbar, or use Alt+Tab. Running and active windows show indicator styling; right-click a taskbar button for *Activate/Minimize*, *New window*, *Pin/Unpin*, or *Close window*. Right-click empty taskbar space for *Taskbar settings*, *Display settings*, *System Monitor*, or *Open Terminal*. |
| Desktop icons & context menu | Icons on `~/Desktop/` (plus the live *Install GYos* shortcut) appear on the desktop. Right-click empty desktop space for *New Folder*, *New Text File*, *Open Terminal Here*, *Display Settings*, *Personalize*, and *Refresh Desktop*. |
| Minimize and restore | Click the active taskbar icon to minimize it; click again to restore it. |
| Arrange windows | Use the dark titlebar buttons (`minimize`, `maximize`, `close`) and snapping shortcuts such as Super+Left and Super+Right. |
| Volume Mixer | Click the speaker icon or press Super+V to adjust master and microphone volume, switch PipeWire output sinks, control per-application streams, or launch full mixer (`pavucontrol`). |
| Quick settings | Click the tools/settings icon or press Super+A. View the current IP address, check volume, toggle Do not disturb, switch backgrounds, or jump directly to Display / All settings. |
| Notifications | Click the bell or press Super+N. Review, dismiss, or clear notifications. Do not disturb keeps incoming notifications in history. |
| Calendar | Click the clock or press Super+C. Press Escape to return to the desktop. |
| Settings | Press Super+I or choose All settings in quick settings. |
| Files | Press Super+E to open **Thunar** (`thunar`), with archive support and an *Open Terminal Here* context action. Double-click `.deb` packages to inspect and install them via **Software**. |
| System Monitor | Press Ctrl+Shift+Escape to view performance, processes, storage, and System Health diagnostics. |
| Screenshots | Press Print for a full-screen capture or Shift+Print to select a region. Captures save under `~/Pictures/Screenshots/` and copy to the Wayland clipboard. |

Version 1.1.0 keeps these conventions across both the live image and installed systems. On the live desktop, an **Install GYos** shortcut appears on the desktop and in Start; it is omitted automatically after installation. Installed sessions present `gyos-greeter-ui` (with automatic local user discovery, password focus, and discreet bottom-right session/power controls) and do not open a terminal window at startup.

## Personalization & Display

Press Super+I to open **Settings**. Changes apply immediately to the GYos shell and native applications. Live session preferences reset on restart, while installed accounts persist preferences across restarts.

| Setting | Behavior |
| --- | --- |
| Appearance | Dark (`#0a0a0a`) is the GYos default. Light uses `#fafafa` Vercel surfaces. System follows the desktop color scheme. |
| Accent color | Mono (default), Blue, Emerald, Violet, Amber, Sky, Mint, and Iris highlight active selections and controls. |
| Desktop background | Choose Obsidian (default), Carbon, Ocean, Dusk, or Forest, or select a local photo. |
| Display (`wlr-randr`) | Select connected outputs, resolution, refresh rate (`Hz`), scale (`100%`–`200%`), and rotation, then save changes persistently to `~/.config/gyos/display.sh`. |
| Taskbar & Desktop | Configure alignment (`Centered` / `Left`), taskbar size (`Compact` / `Standard` / `Large`), keyboard layout (`us`, `de`, `ch`, `at`, `fr`, `gb`), window labels on taskbar, desktop icons visibility, 12-hour clock, or reset pinned apps. |
| VMware 3D (`vmwgfx`) | `gyos-session`, `gyos-greeter`, and `labwc/autostart` automatically select `WLR_RENDERER=pixman` alongside `GSK_RENDERER=cairo`, `GDK_DISABLE=vulkan`, and `WLR_NO_HARDWARE_CURSORS=1` (imported into `systemd --user` and D-Bus activation), with a Cairo fallback in `gyos-shell`. |
| Accessibility | High contrast (`#000000`/`#ffffff` surfaces), Larger text (120%), and Reduce motion. |
