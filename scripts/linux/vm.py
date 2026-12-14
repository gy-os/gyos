#!/usr/bin/env python3
"""Boot a GYos ISO or verify it over QEMU's serial console and QMP."""

import argparse
import base64
import gzip
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import socket
import struct
import subprocess
import tempfile
import time
import uuid
import zlib

QEMU = "qemu-system-x86_64"
OVMF = Path("/usr/share/OVMF")
PROJECT = Path(__file__).resolve().parents[2]


def accelerator(force_tcg):
    if not force_tcg and os.access("/dev/kvm", os.R_OK | os.W_OK):
        try:
            probe = subprocess.run(
                [QEMU, "-machine", "none", "-accel", "kvm", "-display", "none",
                 "-nodefaults", "-S", "-qmp", "stdio"],
                input='{"execute":"qmp_capabilities"}\n{"execute":"quit"}\n',
                text=True, capture_output=True, timeout=5, check=False,
            )
            if probe.returncode == 0:
                return "kvm"
        except subprocess.TimeoutExpired:
            pass
    return "tcg"


def qemu_options(iso, firmware, accel, directory):
    command = [
        QEMU, "-machine", "q35", "-accel", accel, "-cpu",
        "host" if accel == "kvm" else "max", "-smp", "2", "-m", "2048",
        "-boot", "order=d,menu=off", "-nic", "user,model=e1000",
        "-cdrom", str(iso), "-monitor", "none", "-vga", "none", "-device", "virtio-vga",
    ]
    if firmware == "uefi":
        variables = directory / "OVMF_VARS.fd"
        shutil.copyfile(OVMF / "OVMF_VARS_4M.fd", variables)
        command += [
            "-drive", f"if=pflash,unit=0,format=raw,readonly=on,file={OVMF / 'OVMF_CODE_4M.fd'}",
            "-drive", f"if=pflash,unit=1,format=raw,file={escape_qemu_path(variables)}",
        ]
    return command


def escape_qemu_path(path):
    return str(path).replace(",", ",,")


def manual(args, accel):
    vm_cache = args.cache / "vm"
    vm_cache.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="run-", dir=vm_cache) as temporary:
        state = Path(temporary)
        log_root = PROJECT / ".artifacts" / "qemu"
        log_root.mkdir(parents=True, exist_ok=True)
        log_dir = Path(tempfile.mkdtemp(prefix="run-", dir=log_root))
        serial = log_dir / "serial.log"
        console = f"stdio,id=console,mux=on,signal=off,logfile={escape_qemu_path(serial)}"
        command = qemu_options(args.iso, args.firmware, accel, state)
        command += ["-chardev", console, "-serial", "chardev:console", "-mon", "chardev=console",
                    "-display", "none" if args.headless else "gtk"]
        if args.disk:
            disk = state / "gyos.qcow2"
            subprocess.run(["qemu-img", "create", "-f", "qcow2", str(disk),
                            f"{args.disk}G"], check=True)
            command += ["-drive", f"format=qcow2,if=virtio,file={escape_qemu_path(disk)}"]
        print(f"QEMU {args.firmware.upper()} / {accel.upper()} — Serial: {serial}", flush=True)
        return subprocess.run(command, check=False).returncode


def connect(path, process, deadline):
    client = socket.socket(socket.AF_UNIX)
    try:
        while time.monotonic() < deadline:
            if process.poll() is not None:
                raise RuntimeError(f"QEMU exited early ({process.returncode})")
            try:
                client.connect(str(path))
                return client
            except (FileNotFoundError, ConnectionRefusedError):
                time.sleep(0.1)
        raise TimeoutError(f"Timed out opening {path.name}")
    except BaseException:
        client.close()
        raise


class SocketReader:
    def __init__(self, client, log, deadline):
        self.client = client
        self.log = log
        self.deadline = deadline
        self.pending = b""

    def read(self):
        remaining = self.deadline - time.monotonic()
        if remaining <= 0:
            raise TimeoutError(f"Timed out reading {self.log.name}")
        self.client.settimeout(remaining)
        chunk = self.client.recv(65536)
        self.log.write(chunk)
        self.log.flush()
        self.pending += chunk
        return bool(chunk)

    def until(self, pattern):
        while True:
            match = pattern.search(self.pending)
            if match:
                self.pending = self.pending[match.end():]
                return match
            if not self.read():
                raise RuntimeError(f"Early end of {self.log.name}")

    def qmp_message(self):
        newline = self.until(re.compile(rb"([^\n]*)\n"))
        return json.loads(newline[1])


class Qmp:
    def __init__(self, stream):
        self.stream = stream
        self.shutdown = None
        if "QMP" not in self.stream.qmp_message():
            raise RuntimeError("Missing QMP greeting")
        self.request("qmp_capabilities")

    def request(self, name, arguments=None):
        request = {"execute": name, "id": name}
        if arguments is not None:
            request["arguments"] = arguments
        self.stream.client.sendall(json.dumps(request).encode() + b"\n")
        while True:
            message = self.stream.qmp_message()
            if message.get("event") == "SHUTDOWN":
                self.shutdown = message.get("data", {})
            if message.get("id") == name:
                if "error" in message:
                    raise RuntimeError(str(message["error"]))
                return

    def wait_for_guest_shutdown(self):
        while self.shutdown is None:
            message = self.stream.qmp_message()
            if message.get("event") == "SHUTDOWN":
                self.shutdown = message.get("data", {})
        if self.shutdown.get("guest") is not True or self.shutdown.get("reason") != "guest-shutdown":
            raise RuntimeError(f"Unexpected shutdown event: {self.shutdown}")


def check_guest(serial, name, command):
    token = uuid.uuid4().hex
    line = f"( {command} ); printf '\\nGYOS:%s:%s\\n' {token} \"$?\"\n"
    serial.client.sendall(line.encode())
    result = serial.until(re.compile(rb"\r?\nGYOS:" + token.encode() + rb":(\d+)\r?\n"))
    if int(result[1]) != 0:
        raise RuntimeError(f"Guest check failed: {name} (exit {result[1].decode()})")
    print(f"  PASS {name}", flush=True)


def smoke(args, firmware, accel, log_dir):
    release = re.fullmatch(r"gyos-(\d+\.\d+\.\d+)-amd64\.iso", args.iso.name)
    version = release[1] if release else (PROJECT / "VERSION").read_text().strip()
    checks = [
        ("kernel", 'test "$(uname -m)" = x86_64 && release=$(uname -r) && uname -a && '
         'dpkg-query -W "linux-image-$release" && test -d "/lib/modules/$release"'),
        ("live filesystem", 'test "$(findmnt -n -o FSTYPE /)" = overlay && '
         'findmnt -t squashfs && livefile=$(mktemp "$HOME/.gyos-smoke.XXXXXX") && rm "$livefile"'),
        ("systemd and services", 'test "$(cat /proc/1/comm)" = systemd && '
         'for unit in multi-user.target systemd-logind dbus systemd-networkd systemd-resolved; do '
         'systemctl is-active "$unit" || exit 1; done'),
        ("PAM console login", 'test "$(id -un)" = gyos && test "$(id -u)" -ge 1000 && '
         'test "$(id -Gn)" = gyos && test "$(tty)" = /dev/ttyS0 && '
         'test "$(loginctl show-session "$XDG_SESSION_ID" -p Name --value)" = gyos'),
        ("GYos identity", 'cat /etc/os-release && . /etc/os-release && test "$ID" = gyos && '
         f'test "$VERSION_ID" = {shlex.quote(version)} && '
         'test "$ID_LIKE" = debian && test "$(hostname)" = gyos'),
        ("firmware", "test -d /sys/firmware/efi" if firmware == "uefi" else
         "test ! -d /sys/firmware/efi"),
        ("DHCP and DNS", 'for n in $(seq 1 30); do '
         'if ip -4 route show default | grep -q "^default" && '
         'getent ahostsv4 deb.debian.org; then exit 0; fi; sleep 2; done; exit 1'),
        ("APT indices, package download and dpkg", 'set -e; temp=$(mktemp -d); '
         "trap 'rm -rf -- \"$temp\"' EXIT; "
         'mkdir "$temp/lists"; cd "$temp"; '
         'export LC_ALL=C; '
         'apt-get -o APT::Update::Error-Mode=any -o Acquire::Retries=2 -o Acquire::Languages=none '
         '-o Dir::State::lists="$temp/lists" update; '
         'apt-get -o Dir::State::lists="$temp/lists" download hello; '
         'set -- ./hello_*.deb; test "$#" -eq 1; '
         'test "$(dpkg-deb -f "$1" Package)" = hello; '
         'dpkg-query -W apt dpkg debian-archive-keyring'),
    ]
    if version not in ("0.1.0", "0.2.0", "0.3.0", "0.4.0", "0.5.0", "0.6.0", "0.7.0", "0.8.0"):
        checks.extend([
            ("security hardening and firewall",
             'systemctl is-active nftables.service && '
             'test "$(/usr/sbin/sysctl -n kernel.kptr_restrict)" = 2 && '
             'test "$(/usr/sbin/sysctl -n kernel.dmesg_restrict)" = 1 && '
             'test "$(/usr/sbin/sysctl -n kernel.yama.ptrace_scope)" = 1 && '
             'test "$(/usr/sbin/sysctl -n net.ipv4.tcp_syncookies)" = 1'),
            ("performance, zRAM and diagnostics",
             'test -r /etc/default/zramswap && '
             'test -r /etc/systemd/journald.conf.d/20-gyos.conf && '
             'test -r /etc/systemd/system.conf.d/20-gyos-timeouts.conf && '
             'test "$(systemctl is-enabled fstrim.timer)" = enabled && '
             'systemctl is-active zramswap.service && '
             '/usr/sbin/swapon --show && systemd-analyze && free -m'),
        ])
    if version not in ("0.1.0", "0.2.0", "0.3.0", "0.4.0", "0.5.0", "0.6.0", "0.7.0", "0.8.0", "0.9.0", "1.0.0", "1.0.1", "1.1.0"):
        checks.append((
            "GYos GitHub Pages APT repository and GPG signature",
            'set -e; temp=$(mktemp -d); trap "rm -rf -- \\"$temp\\"" EXIT; '
            'mkdir "$temp/lists"; export LC_ALL=C; '
            'apt-get -o APT::Update::Error-Mode=any -o Acquire::Retries=3 '
            '-o Dir::Etc::sourcelist=/dev/null -o Dir::Etc::sourceparts=/etc/apt/sources.list.d '
            '-o Dir::State::lists="$temp/lists" update; '
            'apt-cache -o Dir::State::lists="$temp/lists" policy gyos-shell | grep -q "gy-os.github.io"'
        ))
    logs = log_dir / firmware
    logs.mkdir()
    deadline = time.monotonic() + args.timeout
    # Short Linux socket paths are required by sockaddr_un; permissions are 0700.
    with tempfile.TemporaryDirectory(prefix="gyos-qemu-", dir="/tmp") as temporary:
        state = Path(temporary)
        command = qemu_options(args.iso, firmware, accel, state) + [
            "-display", "none" if args.headless else "gtk", "-no-shutdown", "-qmp", f"unix:{state / 'qmp'},server=on,wait=off",
            "-chardev", f"socket,id=console,path={state / 'serial'},server=on,wait=on",
            "-serial", "chardev:console",
        ]
        print(f"Testing {firmware.upper()} / {accel.upper()} — {logs}", flush=True)
        with (logs / "qemu.log").open("wb") as error_log, \
                (logs / "serial.log").open("wb") as serial_log, \
                (logs / "qmp.jsonl").open("wb") as qmp_log, \
                subprocess.Popen(command, stdout=error_log, stderr=subprocess.STDOUT) as vm:
            try:
                with connect(state / "serial", vm, deadline) as serial_socket, \
                        connect(state / "qmp", vm, deadline) as qmp_socket:
                    serial = SocketReader(serial_socket, serial_log, deadline)
                    qmp = Qmp(SocketReader(qmp_socket, qmp_log, deadline))
                    serial.until(re.compile(rb"gyos@gyos:[^\r\n]*\$ "))
                    if version != "0.1.0":
                        check_graphics(serial, logs)
                    if version not in ("0.1.0", "0.2.0", "0.3.0"):
                        check_desktop_shortcuts(qmp, serial, logs)
                    if version not in ("0.1.0", "0.2.0"):
                        check_launcher_keyboard(serial, qmp)
                    if version not in ("0.1.0", "0.2.0", "0.3.0", "0.4.0"):
                        qmp.request("send-key", {"keys": [{"type": "qcode", "data": key}
                                                         for key in ("meta_l", "e")], "hold-time": 100})
                        check_guest(serial, "Super+E launches Files",
                                    'for n in $(seq 1 20); do if pgrep -u "$(id -u)" -x thunar; '
                                    'then sleep 3; pgrep -a -u "$(id -u)" -x thunar && exit 0; '
                                    'fi; sleep 1; done; exit 1')
                    for name, guest_command in checks:
                        check_guest(serial, name, guest_command)
                    qmp.request("system_powerdown")
                    # Drain serial continuously through the final kernel power-off line.
                    serial.until(re.compile(rb"reboot: Power down"))
                    qmp.wait_for_guest_shutdown()
                    qmp.request("quit")
                    if vm.wait(timeout=10) != 0:
                        raise RuntimeError(f"QEMU exited with {vm.returncode}")
                    print("  PASS controlled guest shutdown", flush=True)
            finally:
                if vm.poll() is None:
                    vm.terminate()
                    try:
                        vm.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        vm.kill()
                        vm.wait()


def decode_b64_block(transcript, begin_marker, end_marker):
    pat = re.compile(
        rb"\r*\n" + begin_marker + rb"\r*\n(.*?)" + end_marker,
        re.DOTALL,
    )
    matches = list(pat.finditer(transcript))
    if not matches:
        return None
    # Strip any asynchronous kernel dmesg line injected onto ttyS0 mid-stream.
    cleaned = re.sub(rb"\[[ \d]+\.\d+\][^\r\n]*(?:\r?\n)?", b"", matches[-1][1])
    cleaned = re.sub(rb"[^A-Za-z0-9+/=]", b"", cleaned)
    return base64.b64decode(cleaned)


def check_graphics(serial, logs):
    script = (PROJECT / "tests" / "guest" / "graphics.sh").read_bytes()
    probe = base64.b64encode(gzip.compress(script, mtime=0)).decode()
    command = (
        'for n in $(seq 1 60); do if systemctl -q is-active graphical.target && '
        'systemctl --user show-environment | grep -q "^WAYLAND_DISPLAY=" && '
        'pgrep -u "$(id -u)" -x xfce4-terminal >/dev/null; then break; fi; sleep 1; done; '
        f"printf %s {probe} | base64 -d | gzip -dc | "
        "timeout 240 systemd-run --user --pipe --wait --collect /bin/sh -s"
    )
    check_guest(serial, "labwc, native Wayland, Mesa EGL, XWayland GLX and frame capture", command)
    transcript = (logs / "serial.log").read_bytes()
    notifications = decode_b64_block(transcript, b"GYOS_NOTIFICATIONS_BEGIN", b"GYOS_NOTIFICATIONS_END")
    if notifications:
        (logs / "notifications.png").write_bytes(notifications)
    installer = decode_b64_block(transcript, b"GYOS_INSTALLER_BEGIN", b"GYOS_INSTALLER_END")
    if installer:
        (logs / "installer.png").write_bytes(installer)
    software = decode_b64_block(transcript, b"GYOS_SOFTWARE_BEGIN", b"GYOS_SOFTWARE_END")
    if software:
        (logs / "software.png").write_bytes(software)
    updates = decode_b64_block(transcript, b"GYOS_UPDATES_BEGIN", b"GYOS_UPDATES_END")
    if updates:
        (logs / "updates.png").write_bytes(updates)
    monitor = decode_b64_block(transcript, b"GYOS_MONITOR_BEGIN", b"GYOS_MONITOR_END")
    if monitor:
        (logs / "monitor.png").write_bytes(monitor)
    greeter_preview = decode_b64_block(transcript, b"GYOS_GREETER_PREVIEW_BEGIN", b"GYOS_GREETER_PREVIEW_END")
    if greeter_preview:
        (logs / "greeter-preview.png").write_bytes(greeter_preview)
    png = decode_b64_block(transcript, b"GYOS_FRAME_BEGIN", b"GYOS_FRAME_END")
    if not png:
        raise RuntimeError("The graphical test did not return a framebuffer")
    if not png.startswith(b"\x89PNG\r\n\x1a\n"):
        raise RuntimeError("The graphical test returned an invalid PNG")
    (logs / "wayland.png").write_bytes(png)


def check_desktop_shortcuts(qmp, serial, logs):
    def send(*keys):
        codes = [{"type": "qcode", "data": key} for key in keys]
        qmp.request("send-key", {"keys": codes, "hold-time": 100})

    # Read the Wayland output directly. VirtIO scanout can lag behind the
    # compositor when the guest is running with software rendering.
    header = (logs / "wayland.png").read_bytes()[:24]
    x = int.from_bytes(header[16:20], "big") - 20
    y = int.from_bytes(header[20:24], "big") - 110
    for key, name in (("v", "volume-mixer"), ("a", "quick-settings"), ("c", "calendar")):
        check_guest(
            serial, f"{name} baseline pixel",
            "systemd-run --user --pipe --wait --collect /bin/sh -c "
            + shlex.quote(f'grim -g "{x},{y} 1x1" -t ppm - | tail -c 3 | od -An -tu1 | xargs > /tmp/gyos-base-pixel && test -s /tmp/gyos-base-pixel'),
        )
        send("meta_l", key)
        open_probe = (
            'base=$(cat /tmp/gyos-base-pixel); '
            'for n in $(seq 1 20); do '
            f'pixel=$(grim -g "{x},{y} 1x1" -t ppm - | tail -c 3 | od -An -tu1 | xargs); '
            'test -n "$pixel" && test "$pixel" != "$base" && exit 0; '
            'sleep 1; done; echo "Last pixel $pixel (base $base)"; exit 1'
        )
        check_guest(serial, f"{name} Super+{key.upper()}",
                    "systemd-run --user --pipe --wait --collect /bin/sh -c " + shlex.quote(open_probe))
        send("esc")
        close_probe = (
            'base=$(cat /tmp/gyos-base-pixel); '
            'for n in $(seq 1 20); do '
            f'pixel=$(grim -g "{x},{y} 1x1" -t ppm - | tail -c 3 | od -An -tu1 | xargs); '
            'test -n "$pixel" && test "$pixel" = "$base" && rm -f /tmp/gyos-base-pixel && exit 0; '
            'sleep 1; done; rm -f /tmp/gyos-base-pixel; echo "Last pixel $pixel (expected $base)"; exit 1'
        )
        check_guest(serial, f"{name} Escape",
                    "systemd-run --user --pipe --wait --collect /bin/sh -c " + shlex.quote(close_probe))


def check_launcher_keyboard(serial, qmp):
    def keypress(key):
        qmp.request("send-key", {"keys": [{"type": "qcode", "data": key}], "hold-time": 45})
        time.sleep(0.35)

    keypress("meta_l")
    time.sleep(0.65)
    for key in ("z", "z", "z", "ret"):
        keypress(key)
    check_guest(serial, "Start search filters unavailable applications",
                'test "$(pgrep -c -u "$(id -u)" -x xfce4-terminal)" -eq 1')
    keypress("esc")
    keypress("meta_l")
    time.sleep(0.65)
    for key in ("t", "e", "r", "m", "i", "n", "a", "l", "ret"):
        keypress(key)
    check_guest(
        serial, "Super, application search, and keyboard launch",
        'for n in $(seq 1 15); do test "$(pgrep -c -u "$(id -u)" -x xfce4-terminal)" -ge 2 && exit 0; '
        'sleep 1; done; exit 1',
    )


def sha256(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


QCODE_MAP = {
    "-": "minus", " ": "spc", ".": "dot", "/": "slash",
}


def qmp_send_text(qmp, text):
    for ch in text:
        if ch.isupper():
            events = [
                {"type": "key", "data": {"down": True, "key": {"type": "qcode", "data": "shift"}}},
                {"type": "key", "data": {"down": True, "key": {"type": "qcode", "data": ch.lower()}}},
                {"type": "key", "data": {"down": False, "key": {"type": "qcode", "data": ch.lower()}}},
                {"type": "key", "data": {"down": False, "key": {"type": "qcode", "data": "shift"}}},
            ]
        else:
            code = QCODE_MAP.get(ch, ch)
            events = [
                {"type": "key", "data": {"down": True, "key": {"type": "qcode", "data": code}}},
                {"type": "key", "data": {"down": False, "key": {"type": "qcode", "data": code}}},
            ]
        qmp.request("input-send-event", {"events": events})
        time.sleep(0.12)


def qmp_key(qmp, *keys, hold=100, delay=0.3):
    events = [{"type": "key", "data": {"down": True, "key": {"type": "qcode", "data": k}}} for k in keys]
    events += [{"type": "key", "data": {"down": False, "key": {"type": "qcode", "data": k}}} for k in reversed(keys)]
    qmp.request("input-send-event", {"events": events})
    time.sleep(delay)


def ppm_to_png(ppm_path, png_path):
    data = ppm_path.read_bytes()
    header_end = 0
    tokens = []
    pos = 0
    while len(tokens) < 4 and pos < len(data):
        if data[pos:pos + 1] in (b" ", b"\n", b"\r", b"\t"):
            pos += 1
            continue
        if data[pos:pos + 1] == b"#":
            nl = data.find(b"\n", pos)
            pos = len(data) if nl == -1 else nl + 1
            continue
        end = pos
        while end < len(data) and data[end:end + 1] not in (b" ", b"\n", b"\r", b"\t"):
            end += 1
        tokens.append(data[pos:end])
        pos = end
        header_end = end + 1
    if len(tokens) != 4 or tokens[0] != b"P6":
        raise RuntimeError(f"Unsupported PPM header in {ppm_path}")
    width, height, maxval = int(tokens[1]), int(tokens[2]), int(tokens[3])
    if maxval != 255:
        raise RuntimeError(f"Unsupported PPM maxval {maxval}")
    pixels = data[header_end:]
    stride = width * 3
    raw = b"".join(b"\x00" + pixels[y * stride:(y + 1) * stride] for y in range(height))

    def chunk(tag, payload):
        return (struct.pack(">I", len(payload)) + tag + payload +
                struct.pack(">I", zlib.crc32(tag + payload) & 0xffffffff))

    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, level=6))
        + chunk(b"IEND", b"")
    )
    png_path.write_bytes(png)


def qmp_screendump_png(qmp, state, png_path):
    ppm = state / "dump.ppm"
    qmp.request("screendump", {"filename": str(ppm)})
    ppm_to_png(ppm, png_path)
    ppm.unlink(missing_ok=True)


def qemu_installed_options(disk, firmware, accel, variables_path):
    command = [
        QEMU, "-machine", "q35", "-accel", accel, "-cpu",
        "host" if accel == "kvm" else "max", "-smp", "2", "-m", "2048",
        "-boot", "order=c,menu=off", "-nic", "user,model=e1000",
        "-drive", f"format=qcow2,if=virtio,file={escape_qemu_path(disk)}",
        "-monitor", "none", "-vga", "none", "-device", "virtio-vga",
    ]
    if firmware == "uefi":
        command += [
            "-drive", f"if=pflash,unit=0,format=raw,readonly=on,file={OVMF / 'OVMF_CODE_4M.fd'}",
            "-drive", f"if=pflash,unit=1,format=raw,file={escape_qemu_path(variables_path)}",
        ]
    return command


def capture_user_grim(serial, png_path, token):
    cmd = (
        f"systemd-run --user --pipe --wait --collect /bin/sh -c "
        f"'f=$(mktemp); grim \"$f\" && printf \"\\n{token}_BEGIN\\n\" && base64 \"$f\" && printf \"{token}_END\\n\"; rm -f \"$f\"'"
    )
    check_guest(serial, f"capture {png_path.name}", cmd)


def extract_b64_artifact(log_path, token, dest_path):
    transcript = log_path.read_bytes()
    png = decode_b64_block(transcript, token.encode() + b"_BEGIN", token.encode() + b"_END")
    if not png:
        raise RuntimeError(f"Missing {token} capture in {log_path}")
    if not png.startswith(b"\x89PNG\r\n\x1a\n"):
        raise RuntimeError(f"Invalid PNG for {token}")
    dest_path.write_bytes(png)


def serial_login(serial, username, password, hostname="gyos-vm"):
    serial.until(re.compile(re.escape(hostname.encode()) + rb" login: "))
    serial.client.sendall(username.encode() + b"\n")
    serial.until(re.compile(rb"Password: "))
    serial.client.sendall(password.encode() + b"\n")
    serial.until(re.compile(re.escape(username.encode()) + rb"@[^:\r\n]+:[^\r\n]*\$ "))


def run_install_firmware(args, firmware, accel, report_dir):
    logs = report_dir / firmware
    logs.mkdir()
    test_user = "gyostest"
    test_full = "GYos Test"
    test_host = "gyos-vm"
    test_pass = "gyos2026test"
    persist_token = f"gyos-persist-{uuid.uuid4().hex}"
    deadline = time.monotonic() + args.timeout

    vm_cache = args.cache / "vm"
    vm_cache.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=f"install-{firmware}-", dir=vm_cache) as disk_tmp, \
            tempfile.TemporaryDirectory(prefix="gyos-inst-", dir="/tmp") as sock_tmp:
        disk_dir = Path(disk_tmp)
        sock_dir = Path(sock_tmp)
        disk = disk_dir / "gyos-install.qcow2"
        subprocess.run(["qemu-img", "create", "-f", "qcow2", str(disk), f"{args.disk}G"], check=True)
        ovmf_vars = disk_dir / "OVMF_VARS.fd"
        if firmware == "uefi":
            shutil.copyfile(OVMF / "OVMF_VARS_4M.fd", ovmf_vars)

        # Stage 1: Boot Live ISO + virtual disk and run Calamares GUI installation.
        print(f"Installing ({firmware.upper()} / {accel.upper()}) onto {args.disk} GiB virtual disk — {logs}", flush=True)
        cmd_stage1 = qemu_options(args.iso, firmware, accel, sock_dir)
        if firmware == "uefi":
            # Replace fresh OVMF_VARS copy with persistent one for installed boot check.
            cmd_stage1[-1] = f"if=pflash,unit=1,format=raw,file={escape_qemu_path(ovmf_vars)}"
        cmd_stage1 += [
            "-drive", f"format=qcow2,if=virtio,file={escape_qemu_path(disk)}",
            "-display", "none" if args.headless else "gtk", "-no-shutdown",
            "-qmp", f"unix:{sock_dir / 'qmp'},server=on,wait=off",
            "-chardev", f"socket,id=console,path={sock_dir / 'serial'},server=on,wait=on",
            "-serial", "chardev:console",
        ]
        with (logs / "stage1-qemu.log").open("wb") as qlog, \
                (logs / "stage1-serial.log").open("wb") as slog, \
                (logs / "stage1-qmp.jsonl").open("wb") as jlog, \
                subprocess.Popen(cmd_stage1, stdout=qlog, stderr=subprocess.STDOUT) as vm:
            try:
                with connect(sock_dir / "serial", vm, deadline) as ss, \
                        connect(sock_dir / "qmp", vm, deadline) as qs:
                    serial = SocketReader(ss, slog, deadline)
                    qmp = Qmp(SocketReader(qs, jlog, deadline))
                    serial.until(re.compile(rb"gyos@gyos:[^\r\n]*\$ "))
                    check_guest(
                        serial, "live session ready for installer",
                        'for n in $(seq 1 60); do if systemctl -q is-active graphical.target && '
                        'systemctl --user show-environment | grep -q "^WAYLAND_DISPLAY=" && '
                        'pgrep -u "$(id -u)" -x gyos-shell >/dev/null; then exit 0; fi; sleep 1; done; exit 1',
                    )
                    check_guest(
                        serial, "launch Calamares installer",
                        'systemd-run --user --no-block --collect /bin/sh -c "/usr/local/bin/gyos-installer -d >/tmp/calamares.log 2>&1"; '
                        'for n in $(seq 1 120); do '
                        'if systemd-run --user --pipe --wait --collect xwininfo -root -tree 2>/dev/null | grep -iE "calamares|install gyos" | grep -qE "[0-9]{3,}x[0-9]{3,}" && '
                        'grep -q "All requirements have been checked\\." /tmp/calamares.log 2>/dev/null; then '
                        '  if grep -q "Requirements not satisfied" /tmp/calamares.log 2>/dev/null; then '
                        '    tail -n 60 /tmp/calamares.log; exit 1; '
                        '  fi; '
                        '  sleep 2; exit 0; '
                        'fi; '
                        'if [ "$n" -gt 10 ] && ! pgrep -x calamares >/dev/null; then '
                        '  tail -n 60 /tmp/calamares.log 2>/dev/null || true; exit 1; '
                        'fi; '
                        'sleep 1; done; tail -n 60 /tmp/calamares.log 2>/dev/null || true; exit 1',
                    )
                    capture_user_grim(serial, logs / "install-welcome.png", "INST_WELCOME")
                    extract_b64_artifact(logs / "stage1-serial.log", "INST_WELCOME", logs / "install-welcome.png")

                    # Welcome -> Location -> Keyboard -> Partition (allow TCG UI transitions to complete).
                    qmp_key(qmp, "alt", "n", delay=4.5)
                    qmp_key(qmp, "alt", "n", delay=5.0)
                    qmp_key(qmp, "alt", "n", delay=4.0)
                    capture_user_grim(serial, logs / "install-partitions.png", "INST_PART")
                    extract_b64_artifact(logs / "stage1-serial.log", "INST_PART", logs / "install-partitions.png")

                    # Partition (Erase disk selected) -> Users
                    qmp_key(qmp, "alt", "n", delay=5.5)
                    qmp_key(qmp, "ctrl", "a", delay=0.25)
                    qmp_send_text(qmp, test_full)
                    qmp_key(qmp, "tab", delay=0.55)
                    qmp_key(qmp, "ctrl", "a", delay=0.25)
                    qmp_send_text(qmp, test_user)
                    qmp_key(qmp, "tab", delay=0.55)
                    qmp_key(qmp, "ctrl", "a", delay=0.25)
                    qmp_send_text(qmp, test_host)
                    qmp_key(qmp, "tab", delay=0.55)
                    qmp_send_text(qmp, test_pass)
                    qmp_key(qmp, "tab", delay=0.55)
                    qmp_send_text(qmp, test_pass)
                    time.sleep(1.0)
                    capture_user_grim(serial, logs / "install-users.png", "INST_USERS")
                    extract_b64_artifact(logs / "stage1-serial.log", "INST_USERS", logs / "install-users.png")

                    # Users -> Summary
                    qmp_key(qmp, "alt", "n", delay=4.5)
                    capture_user_grim(serial, logs / "install-summary.png", "INST_SUMMARY")
                    extract_b64_artifact(logs / "stage1-serial.log", "INST_SUMMARY", logs / "install-summary.png")

                    # Start installation (Alt+I; Calamares has prompt-install: false).
                    qmp_key(qmp, "alt", "i", delay=3.5)
                    print("  Waiting for Calamares installation to finish...", flush=True)
                    # Wait for Calamares installation to finish via /tmp/calamares.log.
                    try:
                        check_guest(
                            serial, "Calamares installation completes",
                            'seen_target=0; '
                            'for n in $(seq 1 450); do '
                            'if grep -qiE "Installation failed|ERROR: Installation failed" /tmp/calamares.log 2>/dev/null; then '
                            '  tail -n 80 /tmp/calamares.log; exit 1; '
                            'fi; '
                            'if [ "$n" -eq 30 ] && ! grep -q "Starting job" /tmp/calamares.log 2>/dev/null; then '
                            '  echo "Installation did not start within 60s"; tail -n 60 /tmp/calamares.log; exit 1; '
                            'fi; '
                            'if mount | grep -q "/tmp/calamares-root-"; then seen_target=1; fi; '
                            'if [ "$seen_target" -eq 1 ] && ! mount | grep -q "/tmp/calamares-root-" && '
                            'grep -qE "completion: succeeded|Unmounting file systems|FinishedPage" /tmp/calamares.log 2>/dev/null; then '
                            '  sleep 4; exit 0; '
                            'fi; '
                            'if ! pgrep -x calamares >/dev/null; then '
                            '  echo "Calamares exited early"; tail -n 80 /tmp/calamares.log 2>/dev/null || true; exit 1; '
                            'fi; '
                            'sleep 2; done; echo "Timed out waiting for installation"; tail -n 80 /tmp/calamares.log 2>/dev/null || true; exit 1',
                        )
                    finally:
                        check_guest(
                            serial, "save stage1 calamares log",
                            'printf "\\nCAL_LOG_BEGIN\\n"; cat /tmp/calamares.log 2>/dev/null || true; printf "\\nCAL_LOG_END\\n"',
                        )
                        raw = (logs / "stage1-serial.log").read_bytes()
                        m = re.search(rb"\r?\nCAL_LOG_BEGIN\r?\n(.*?)\r?\nCAL_LOG_END", raw, re.S)
                        if m:
                            (logs / "stage1-calamares.log").write_bytes(m[1])
                    capture_user_grim(serial, logs / "install-finished.png", "INST_DONE")
                    extract_b64_artifact(logs / "stage1-serial.log", "INST_DONE", logs / "install-finished.png")

                    qmp.request("system_powerdown")
                    serial.until(re.compile(rb"reboot: Power down"))
                    qmp.wait_for_guest_shutdown()
                    qmp.request("quit")
                    if vm.wait(timeout=15) != 0:
                        raise RuntimeError(f"Stage 1 QEMU exited with {vm.returncode}")
                    print("  PASS stage 1 shutdown", flush=True)
            finally:
                if vm.poll() is None:
                    vm.terminate()
                    vm.wait(timeout=5)

        # Stage 2: First boot from installed virtual disk WITHOUT ISO.
        print(f"Booting installed disk ({firmware.upper()}) without ISO...", flush=True)
        deadline_stage2 = time.monotonic() + 480
        for sock_name in ("qmp", "serial"):
            (sock_dir / sock_name).unlink(missing_ok=True)
        cmd_stage2 = qemu_installed_options(disk, firmware, accel, ovmf_vars) + [
            "-display", "none" if args.headless else "gtk", "-no-shutdown",
            "-qmp", f"unix:{sock_dir / 'qmp'},server=on,wait=off",
            "-chardev", f"socket,id=console,path={sock_dir / 'serial'},server=on,wait=on",
            "-serial", "chardev:console",
        ]
        with (logs / "stage2-qemu.log").open("wb") as qlog, \
                (logs / "stage2-serial.log").open("wb") as slog, \
                (logs / "stage2-qmp.jsonl").open("wb") as jlog, \
                subprocess.Popen(cmd_stage2, stdout=qlog, stderr=subprocess.STDOUT) as vm:
            try:
                with connect(sock_dir / "serial", vm, deadline_stage2) as ss, \
                        connect(sock_dir / "qmp", vm, deadline_stage2) as qs:
                    serial = SocketReader(ss, slog, deadline_stage2)
                    qmp = Qmp(SocketReader(qs, jlog, deadline_stage2))
                    serial_login(serial, test_user, test_pass)
                    print("  PASS installed boot & serial login without autologin", flush=True)

                    check_guest(
                        serial, "installed root filesystem, fstab, and live cleanup",
                        'set -e; '
                        'test "$(findmnt -n -o FSTYPE /)" = ext4; '
                        'test ! -d /run/live/medium; '
                        'test "$(hostname)" = "gyos-vm"; '
                        '! id gyos >/dev/null 2>&1; '
                        '! dpkg-query -W calamares >/dev/null 2>&1; '
                        '! dpkg-query -W live-boot >/dev/null 2>&1; '
                        'test ! -e /etc/systemd/system/getty@tty1.service.d/10-live-console.conf; '
                        'test ! -e /etc/systemd/system/serial-getty@ttyS0.service.d/10-live-console.conf; '
                        'test ! -e /etc/polkit-1/rules.d/49-gyos-live-installer.rules; '
                        'test ! -e /usr/share/applications/org.gyos.installer.desktop; '
                        '! grep -q "initial_session" /etc/greetd/config.toml; '
                        'grep -q "UUID=" /etc/fstab',
                    )
                    check_guest(
                        serial, "gyos-greeter-ui graphical login screen active",
                        'for n in $(seq 1 40); do '
                        'if systemctl -q is-active display-manager.service && pgrep -u _greetd -x gyos-greeter-ui >/dev/null; then '
                        'sleep 2; exit 0; fi; sleep 1; done; exit 1',
                    )
                    check_guest(
                        serial, "capture greeter.png",
                        f'uid=$(id -u _greetd); '
                        f'sock=$(printf "%s\\n" {shlex.quote(test_pass)} | sudo -S -k ls "/run/user/$uid" 2>/dev/null | grep "^wayland-" | head -n 1); '
                        f'test -n "$sock"; '
                        f'printf "%s\\n" {shlex.quote(test_pass)} | sudo -S -k -u _greetd env XDG_RUNTIME_DIR="/run/user/$uid" WAYLAND_DISPLAY="$sock" '
                        f'sh -c \'f=$(mktemp); grim "$f" && printf "\\nGREETER_BEGIN\\n" && base64 "$f" && printf "GREETER_END\\n"; rm -f "$f"\'',
                    )
                    extract_b64_artifact(logs / "stage2-serial.log", "GREETER", logs / "greeter.png")

                    # Log into gyos-greeter-ui (first user pre-selected, password focused).
                    qmp_send_text(qmp, test_pass)
                    qmp_key(qmp, "ret", delay=4.0)

                    check_guest(
                        serial, "installed graphical desktop session and services",
                        'set -e; '
                        'for n in $(seq 1 60); do '
                        'if pgrep -u "$(id -u)" -x labwc >/dev/null && pgrep -u "$(id -u)" -x gyos-shell >/dev/null && '
                        'pgrep -u "$(id -u)" -x swaync >/dev/null && pgrep -u "$(id -u)" -x xfce4-terminal >/dev/null && '
                        'systemctl --user show-environment | grep -q "^WAYLAND_DISPLAY="; then '
                        'sleep 6; break; fi; sleep 1; done; '
                        'pgrep -u "$(id -u)" -x labwc; '
                        'pgrep -u "$(id -u)" -x gyos-shell; '
                        'pgrep -u "$(id -u)" -x swaync; '
                        'pgrep -u "$(id -u)" -x xfce4-terminal; '
                        'systemctl --user show-environment | grep -q "^WAYLAND_DISPLAY="; '
                        'for app in settings files monitor editor photos software updates terminal; do test -r "/usr/share/applications/org.gyos.$app.desktop"; done; '
                        'test -x /usr/local/libexec/gyos-pkg-helper; '
                        'test -x /usr/local/bin/gyos-screenshot; '
                        'flatpak --version; '
                        'pgrep -u "$(id -u)" -f polkit-mate-authentication-agent-1; '
                        'systemctl is-active nftables.service; '
                        'systemctl is-active zramswap.service; '
                        'test "$(/usr/sbin/sysctl -n kernel.kptr_restrict)" = 2',
                    )
                    capture_user_grim(serial, logs / "installed-desktop.png", "INST_DESK")
                    extract_b64_artifact(logs / "stage2-serial.log", "INST_DESK", logs / "installed-desktop.png")

                    check_guest(
                        serial, "sudo administrative privileges",
                        f'printf "%s\\n" {shlex.quote(test_pass)} | sudo -S -k id -u | grep -qx 0',
                    )
                    check_guest(
                        serial, "installed network, DNS, and APT",
                        f'set -e; '
                        'for n in $(seq 1 30); do if ip -4 route show default | grep -q "^default" && getent ahostsv4 deb.debian.org; then break; fi; sleep 2; done; '
                        f'printf "%s\\n" {shlex.quote(test_pass)} | sudo -S -k apt-get -q update; '
                        'temp=$(mktemp -d); trap "rm -rf -- $temp" EXIT; cd "$temp"; apt-get download hello; '
                        'test "$(dpkg-deb -f ./hello_*.deb Package)" = hello',
                    )
                    check_guest(
                        serial, "write persistent file and GSettings preferences",
                        f'set -e; printf "%s\\n" {shlex.quote(persist_token)} > "$HOME/gyos-persist.txt"; sync; '
                        'systemd-run --user --pipe --wait --collect /bin/sh -c '
                        '"gsettings set org.gyos.Desktop appearance light && gsettings set org.gyos.Desktop clock-12h true"',
                    )

                    qmp.request("system_powerdown")
                    serial.until(re.compile(rb"reboot: Power down"))
                    qmp.wait_for_guest_shutdown()
                    qmp.request("quit")
                    if vm.wait(timeout=15) != 0:
                        raise RuntimeError(f"Stage 2 QEMU exited with {vm.returncode}")
                    print("  PASS stage 2 shutdown", flush=True)
            finally:
                if vm.poll() is None:
                    vm.terminate()
                    vm.wait(timeout=5)

        # Stage 3: Second boot from installed virtual disk to verify persistence.
        print(f"Verifying persistence across reboot ({firmware.upper()})...", flush=True)
        deadline_stage3 = time.monotonic() + 480
        for sock_name in ("qmp", "serial"):
            (sock_dir / sock_name).unlink(missing_ok=True)
        cmd_stage3 = qemu_installed_options(disk, firmware, accel, ovmf_vars) + [
            "-display", "none" if args.headless else "gtk", "-no-shutdown",
            "-qmp", f"unix:{sock_dir / 'qmp'},server=on,wait=off",
            "-chardev", f"socket,id=console,path={sock_dir / 'serial'},server=on,wait=on",
            "-serial", "chardev:console",
        ]
        with (logs / "stage3-qemu.log").open("wb") as qlog, \
                (logs / "stage3-serial.log").open("wb") as slog, \
                (logs / "stage3-qmp.jsonl").open("wb") as jlog, \
                subprocess.Popen(cmd_stage3, stdout=qlog, stderr=subprocess.STDOUT) as vm:
            try:
                with connect(sock_dir / "serial", vm, deadline_stage3) as ss, \
                        connect(sock_dir / "qmp", vm, deadline_stage3) as qs:
                    serial = SocketReader(ss, slog, deadline_stage3)
                    qmp = Qmp(SocketReader(qs, jlog, deadline_stage3))
                    serial_login(serial, test_user, test_pass)
                    check_guest(
                        serial, "gyos-greeter-ui ready on second boot",
                        'for n in $(seq 1 40); do if systemctl -q is-active display-manager.service && pgrep -u _greetd -x gyos-greeter-ui >/dev/null; then sleep 7; exit 0; fi; sleep 1; done; exit 1',
                    )
                    qmp_send_text(qmp, test_pass)
                    qmp_key(qmp, "ret", delay=4.0)

                    check_guest(
                        serial, "persisted file and desktop preferences after reboot",
                        'set -e; '
                        'for n in $(seq 1 60); do if pgrep -u "$(id -u)" -x gyos-shell >/dev/null && '
                        'systemctl --user show-environment | grep -q "^WAYLAND_DISPLAY="; then sleep 6; break; fi; sleep 1; done; '
                        'pgrep -u "$(id -u)" -x gyos-shell; '
                        'systemctl --user show-environment | grep -q "^WAYLAND_DISPLAY="; '
                        f'test "$(cat "$HOME/gyos-persist.txt")" = {shlex.quote(persist_token)}; '
                        'systemd-run --user --pipe --wait --collect /bin/sh -c '
                        '"gsettings get org.gyos.Desktop appearance | grep -Fxq \\"\'light\'\\" && '
                        'gsettings get org.gyos.Desktop clock-12h | grep -Fxq true"',
                    )
                    capture_user_grim(serial, logs / "installed-persisted.png", "INST_PERSIST")
                    extract_b64_artifact(logs / "stage3-serial.log", "INST_PERSIST", logs / "installed-persisted.png")

                    qmp.request("system_powerdown")
                    serial.until(re.compile(rb"reboot: Power down"))
                    qmp.wait_for_guest_shutdown()
                    qmp.request("quit")
                    if vm.wait(timeout=15) != 0:
                        raise RuntimeError(f"Stage 3 QEMU exited with {vm.returncode}")
                    print("  PASS stage 3 persistence & shutdown", flush=True)
            finally:
                if vm.poll() is None:
                    vm.terminate()
                    vm.wait(timeout=5)


def install_test(args, accel):
    root = PROJECT / ".artifacts" / "tests"
    root.mkdir(parents=True, exist_ok=True)
    report = Path(tempfile.mkdtemp(prefix="install-", dir=root))
    before = sha256(args.iso)
    firmwares = ("bios", "uefi") if args.firmware == "both" else (args.firmware,)
    passed = []
    error = None
    try:
        for firmware in firmwares:
            run_install_firmware(args, firmware, accel, report)
            passed.append(firmware)
        if sha256(args.iso) != before:
            raise RuntimeError("ISO changed during install tests")
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as failure:
        error = str(failure)
        print(f"FAIL — {error}", flush=True)
    result = {
        "iso": args.iso.name,
        "sha256": before,
        "accelerator": accel,
        "qemu_version": subprocess.check_output([QEMU, "--version"], text=True).splitlines()[0],
        "disk_gib": args.disk,
        "passed_firmware": passed,
        "finished_utc": datetime.now(timezone.utc).isoformat(),
        "result": "pass" if error is None else "fail",
        "error": error,
    }
    receipt = report / "install-result.json"
    receipt.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(f"Install test report: {receipt}", flush=True)
    return 0 if error is None else 1


def test(args, accel):
    root = PROJECT / ".artifacts" / "tests"
    root.mkdir(parents=True, exist_ok=True)
    report = Path(tempfile.mkdtemp(prefix="smoke-", dir=root))
    before = sha256(args.iso)
    firmwares = ("bios", "uefi") if args.firmware == "both" else (args.firmware,)
    passed = []
    error = None
    try:
        for firmware in firmwares:
            smoke(args, firmware, accel, report)
            passed.append(firmware)
        if sha256(args.iso) != before:
            raise RuntimeError("ISO changed during the tests")
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as failure:
        error = str(failure)
        print(f"FAIL — {error}", flush=True)
    result = {
        "iso": args.iso.name,
        "sha256": before,
        "accelerator": accel,
        "qemu_version": subprocess.check_output([QEMU, "--version"], text=True).splitlines()[0],
        "passed_firmware": passed,
        "finished_utc": datetime.now(timezone.utc).isoformat(),
        "result": "pass" if error is None else "fail",
        "error": error,
    }
    receipt = report / "result.json"
    receipt.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(f"Test report: {receipt}", flush=True)
    return 0 if error is None else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("run", "test", "install"))
    parser.add_argument("iso", type=Path)
    parser.add_argument("cache", type=Path)
    parser.add_argument("--firmware", choices=("uefi", "bios", "both"), default="uefi")
    parser.add_argument("--headless", action="store_true")
    parser.add_argument("--tcg", action="store_true")
    parser.add_argument("--disk", type=int, default=0, choices=range(129), metavar="GiB")
    parser.add_argument("--timeout", type=int, default=600)
    args = parser.parse_args()
    args.iso = args.iso.resolve(strict=True)
    if not args.iso.is_file():
        parser.error("ISO must be a regular file")
    if args.mode == "run":
        if args.firmware == "both":
            parser.error("run requires one firmware")
        return manual(args, accelerator(args.tcg))
    if args.mode == "install":
        if args.disk < 8:
            args.disk = 12
        return install_test(args, accelerator(args.tcg))
    return test(args, accelerator(args.tcg))


if __name__ == "__main__":
    raise SystemExit(main())
