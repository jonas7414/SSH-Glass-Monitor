"""Exercise the actual installed x64 application on a disposable Windows runner."""

import ctypes as ct
from contextlib import ExitStack
import json
import os
import subprocess
import sys
import time
import threading
import traceback
from ctypes import wintypes as wt
from pathlib import Path
from zipfile import ZipFile

from PIL import ImageGrab

ROOT = Path.cwd()
DATA = Path(os.environ["APPDATA"]) / "OxideTerm"
EXE = Path(os.environ["LOCALAPPDATA"]) / "Programs/OxideTerm/oxideterm-native.exe"
(ZIP,) = (ROOT / "dist").glob("SSH-Glass-*-Windows-x64.zip")
OUT = ROOT / "evidence"
OUT.mkdir(exist_ok=True)
PLUGIN_ID = json.loads((ROOT / "overlay/plugin.json").read_bytes())["id"]
assert PLUGIN_ID == "io.github.ssh-glass-monitor"
PLUGIN = DATA / "plugins" / PLUGIN_ID
u = ct.windll.user32
u.SetProcessDPIAware()
u.GetForegroundWindow.restype = wt.HWND
u.GetWindowTextW.argtypes = (wt.HWND, wt.LPWSTR, ct.c_int)
width, height = u.GetSystemMetrics(0), u.GetSystemMetrics(1)


# GitHub only publishes ten notice annotations per step. Keep the complete
# lifecycle together, including first failure, retry and re-approval evidence.
observations = []


def log(message):
    if BACKEND:
        observations.append(message)
        print(message, flush=True)
    else:
        print(f"::notice title=Test::{message}", flush=True)


def title(h):
    text = ct.create_unicode_buffer(256)
    u.GetWindowTextW(h, text, len(text))
    return text.value


def rect(h):
    r = wt.RECT()
    u.GetWindowRect(h, ct.byref(r))
    return (r.left, r.top, r.right, r.bottom)


def click(x, y, *, popup=None, settle=.4):
    u.SetCursorPos(x, y)
    if popup:
        # Moving away dismisses a tooltip on the next frame. Click immediately.
        assert u.IsWindowVisible(popup)
    else:
        time.sleep(0.18)
    u.mouse_event(2, 0, 0, 0, 0)
    time.sleep(0.08)
    u.mouse_event(4, 0, 0, 0, 0)
    time.sleep(settle)


HOST = os.environ.get("OXIDETERM_VERSION", "2.6.0")
LEGACY = HOST == "2.0.13"
BACKEND = os.environ.get("TEST_SSH_BACKEND", "")
FORCE_LOCK = "--locked" in sys.argv
DIRECT = "--direct" in sys.argv or FORCE_LOCK
assert not DIRECT or BACKEND in ("builtin", "openssh")
assert not BACKEND or HOST == "2.6.0" and BACKEND in ("builtin", "openssh")
# Enable button, active row power button and active row uninstall button.
ENABLE, DISABLE, REMOVE = {
    "2.0.13": ((897, 519), (897, 519), (937, 519)),
    "2.6.0": ((892, 439), (892, 469), (928, 469)),
    "2.7.0-beta.4": ((879, 403), (879, 433), (915, 433)),
}[HOST]
incomplete = threading.Event()
streams = set()
sampler_starts = []
samples = []
shells = []
terminals = {}
link_drops = {}
LINK_LOSS = "--link-loss" in sys.argv
reports = []
DETAILS = "--details" in sys.argv
# A hosted Windows runner has no Linux utmp database. Use reserved addresses
# and a fixed pair of login records instead of disclosing real user identities.
LOGINS = "A alex 2026-01-20 09:10 (192.0.2.24)\nA sam 2026-01-20 10:45 (2001:db8::18)\nU 2 2\n"


async def process_report(metric):
    import asyncio

    import psutil

    # Only short process names are exported. Use the runner's own counters.
    def snapshot():
        values = {}
        for p in psutil.process_iter(["pid", "name", "cpu_times", "memory_info", "create_time"]):
            info = p.info
            cpu = info["cpu_times"]
            mem = info["memory_info"]
            if p.pid and cpu and mem and info["name"]:
                values[(p.pid, info["create_time"])] = (cpu.user + cpu.system, mem.rss, info["name"])
        return values

    # A quiet runner can round every per-process delta to zero. Give the
    # first CPU report a short, measurable load which ends before refresh.
    load = None
    if metric == "pc" and metric not in reports:
        load = await asyncio.create_subprocess_exec(
            sys.executable,
            "-c",
            "import time\nstop=time.monotonic()+1.2\nwhile time.monotonic() < stop: pass",
        )
        await asyncio.sleep(0.15)
    before = snapshot()
    start = time.monotonic()
    if metric == "pc":
        await asyncio.sleep(0.25)
    current = snapshot() if metric == "pc" else before
    elapsed = time.monotonic() - start
    total = psutil.virtual_memory().total
    ranked = []
    for key, (cpu, rss, name) in current.items():
        if key not in before:
            continue
        usage = max(0, cpu - before[key][0]) / elapsed if metric == "pc" else rss / total
        ranked.append((usage * 100, key[0], name))
    rows = sorted(ranked, reverse=True)[:5]
    assert len(rows) == 5
    if load:
        assert any(pid == load.pid and value > 0 for value, pid, _ in rows)
        await load.wait()
        log(f"CPU load PID {load.pid} measured in top five")
    reports.append(metric)
    return "".join(f"P {pid} {value:.6f} {name}\n" for value, pid, name in rows) + "END\n"


def setup_endpoint():
    # Both real clients use a throwaway identity on a clean hosted runner.
    import asyncio
    import uuid

    import asyncssh
    import psutil

    profile = Path(os.environ["USERPROFILE"]) / ".ssh"
    profile.mkdir(exist_ok=True)
    key = profile / "id_ed25519"
    if key.exists():
        raise RuntimeError("Expected a fresh runner without a client identity")
    public = profile / "id_ed25519.pub"
    if BACKEND:
        assert not public.exists()
        # Both backends must accept the exact same unencrypted OpenSSH format.
        keygen = Path(os.environ["SystemRoot"]) / "System32/OpenSSH/ssh-keygen.exe"
        subprocess.run([keygen, "-q", "-t", "ed25519", "-N", "", "-f", key], check=True)
    else:
        client = asyncssh.generate_private_key("ssh-ed25519")
        client.write_private_key(key)
        client.write_public_key(public)
    server = asyncssh.generate_private_key("ssh-ed25519")
    ready = threading.Event()
    script = (ROOT / "overlay/src/sample.sh").read_text().strip()
    port = 22983
    addr = "127.0.0.1"
    with (profile / "known_hosts").open("ab") as dest:
        for number in (port, port + 1):
            dest.write(f"[{addr}]:{number} ".encode() + server.export_public_key())

    async def respond(process):
        if not process.command:
            received = []
            shells.append(received)
            if LINK_LOSS:
                loop = asyncio.get_running_loop()
                abort = process.channel.get_connection().abort
                link_drops[process] = lambda: loop.call_soon_threadsafe(abort)
            terminals[process] = received
            try:
                process.stdout.write(
                    "Windows CI  |  SSH connection established\r\n"
                    "Monitoring live host counters over loopback SSH\r\n\r\n"
                    "monitor@loopback $ "
                )
                while True:
                    try:
                        data = await process.stdin.read(4096)
                        if not data:
                            break
                        # Only count individual test keystrokes. A shell also receives
                        # automated probe commands with random marker strings.
                        if len(data) == 1 and "a" <= data <= "z":
                            received.append(data)
                            process.stdout.write(data)
                    except asyncssh.TerminalSizeChanged:
                        # A new PTY size is normal during a desktop or window change.
                        continue
            finally:
                terminals.pop(process, None)
                link_drops.pop(process, None)
            return
        # Reject unrelated commands. The Windows runner provides the same
        # counter format as Linux /proc and df, measured at every real poll.
        if process.command.replace("\r", "").strip() != script:
            process.exit(1)
            return
        sampler_starts.append(time.monotonic())
        streams.add(process)
        try:
            await sample(process)
        finally:
            streams.discard(process)

    async def sample(process):
        async for tick in process.stdin:
            request = tick.strip()
            if request in ("pc", "pm"):
                process.stdout.write(await process_report(request))
                continue
            if request not in ("", "u"):
                raise ValueError("Unexpected sampling flags")
            logins = LOGINS if request == "u" else ""
            cpu = psutil.cpu_times()
            total = round((cpu.user + cpu.system + cpu.idle) * 1000)
            idle = round(cpu.idle * 1000)
            mem = psutil.virtual_memory()
            net = psutil.net_io_counters()
            disk = psutil.disk_usage(EXE.anchor)
            sample = (
                f"C {total} {idle}\nM {mem.total // 1024} {mem.available // 1024}\n"
                f"N {net.bytes_recv} {net.bytes_sent}\nT {time.time() - psutil.boot_time():.1f}\n"
                f"D {round(disk.percent)}% {disk.total // 1024} {disk.used // 1024} {disk.free // 1024} /\n{logins}END\n"
            )
            if incomplete.is_set():
                sample = "C 100 10\nT 110\nN 1 1\nEND\n"
            process.stdout.write(sample)
            samples.append((time.monotonic(), process.get_extra_info("sockname")[1], sample))

    async def listen():
        listener = await asyncssh.listen(
            addr,
            port,
            server_host_keys=[server],
            authorized_client_keys=str(public),
            line_editor=False,
            process_factory=respond,
        )
        second = await asyncssh.listen(
            addr,
            port + 1,
            server_host_keys=[server],
            authorized_client_keys=str(public),
            line_editor=False,
            process_factory=respond,
        )
        ready.set()
        await asyncio.gather(listener.wait_closed(), second.wait_closed())

    threading.Thread(target=asyncio.run, args=(listen(),), daemon=True).start()
    assert ready.wait(8), "SSH server unavailable"
    uid = str(uuid.uuid4())
    stamp = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    profile_data = {
        "id": uid,
        "version": 1,
        "name": "Loopback",
        "host": addr,
        "port": port,
        "username": "monitor",
        "auth": {"type": "key", "key_path": str(key), "has_passphrase": False},
        "options": {
            "keep_alive_interval": 0,
            "compression": False,
            "agent_forwarding": False,
            "ssh_algorithms": {},
        },
        "created_at": stamp,
        "updated_at": stamp,
        "last_used_at": stamp,
    }
    return {"version": 1, "connections": [profile_data], "groups": [], "recent": [uid]}


u.FindWindowW.argtypes = (wt.LPCWSTR, wt.LPCWSTR)
u.FindWindowW.restype = wt.HWND
results = {}


def save_window(name, hwnd):
    box = rect(hwnd)
    img = ImageGrab.grab(include_layered_windows=True).crop(box)
    img.save(OUT / (name + ".png"))
    img.save(OUT / (name + ".webp"), lossless=True, method=6)
    return img


def start_app():
    import win32gui
    import win32process

    app = subprocess.Popen([EXE], env=dict(os.environ, SSH_GLASS_CI_TIMING="1"))

    def find_window(handle, owned):
        if (win32gui.IsWindowVisible(handle)
                and win32process.GetWindowThreadProcessId(handle)[1] == app.pid
                and title(handle) == "OxideTerm"):
            owned.append(handle)
        return True

    # The hosted runner's console can still own focus during a cold launch.
    # Never click a desktop coordinate until the actual application owns it.
    started = time.monotonic()
    while time.monotonic() - started < 30:
        assert app.poll() is None, f"OxideTerm exited at startup: {app.returncode}"
        owned = []
        win32gui.EnumWindows(find_window, owned)
        if owned:
            hwnd = owned[0]
            if u.GetForegroundWindow() != hwnd:
                u.SetForegroundWindow(hwnd)
            if u.GetForegroundWindow() == hwnd and time.monotonic() - started >= 7:
                break
        time.sleep(.25)
    else:
        raise AssertionError(f"No foreground OxideTerm for PID {app.pid}, matching windows={len(owned)}")
    u.MoveWindow(hwnd, 0, 0, 1024, 720, True)
    time.sleep(1)
    return app, hwnd


def plugin_processes(app):
    import psutil

    return [p for p in psutil.Process(app.pid).children()
            if p.name().lower() == "oxide-hud.exe"]


def manager(hwnd):
    click(29, 194)
    for _ in range(24):
        if title(hwnd) == "Plugin Manager":
            break
        time.sleep(0.2)
    assert title(hwnd) == "Plugin Manager", title(hwnd)
    time.sleep(1)


def launch(config, first=False, blocked=False):
    (DATA / "connections.json").write_text(json.dumps(config))
    app, hwnd = start_app()
    if first:
        click(176, 661)
        time.sleep(1)
        manager(hwnd)
        assert not plugin_processes(app) and not streams
        save_window("disabled", hwnd)
        click(*ENABLE)
        time.sleep(2)
        save_window("enabled", hwnd)
        click(478 if LEGACY else 442, 46)
        time.sleep(1)
    samples.clear()
    start = time.monotonic()
    if LEGACY:
        click(31, 124)
        time.sleep(1)
        click(136, 145)
    click(427, 520)
    u.SetCursorPos(180, 610)
    if blocked:
        # Use a real, reachable endpoint and an active terminal. A failed login
        # or an inactive plugin must not be counted as a successful denial.
        time.sleep(12)
        assert title(hwnd) == "Loopback" and len(plugin_processes(app)) == 1
        type_key(ord("Q"))
        time.sleep(1)
        assert any("q" in shell for shell in shells)
        assert not sampler_starts and not samples and not streams
        assert not u.FindWindowW("OxideGlassV1", "SSH Glass")
        save_window("proxy-blocked", hwnd)
        return app, hwnd, None
    # Do not switch tabs or manually refresh to rescue a failed first sample.
    for _ in range(60):
        h = u.FindWindowW("OxideGlassV1", "SSH Glass")
        if len(samples) >= 3 and h and u.IsWindowVisible(h):
            break
        time.sleep(0.4)
    else:
        raise RuntimeError(f"No HUD, SSH polls {len(samples)}, foreground {title(hwnd)}, "
                           f"terminals={len(terminals)}, starts={len(sampler_starts)}, "
                           f"streams={len(streams)}, children={len(plugin_processes(app))}")
    import psutil

    pid = wt.DWORD()
    u.GetWindowThreadProcessId(h, ct.byref(pid))
    child = psutil.Process(pid.value)
    assert Path(child.exe()).samefile(PLUGIN / "bin/oxide-hud.exe")
    assert child.ppid() == app.pid and title(hwnd) == "Loopback"
    assert samples[-1][1] == config["connections"][0]["port"]
    assert samples[0][0] >= start and terminals
    log(f"{HOST} first sample in {samples[0][0]-start:.3f}s from connect action, "
        f"{len(samples)} readings, HUD visible without a tab switch, plugin PID {child.pid}")
    return app, hwnd, h


def inspect(name, owner, hud, save=True):
    time.sleep(1)
    assert title(u.GetForegroundWindow()) == "Loopback" and u.IsWindowVisible(hud)
    box = wt.RECT()
    u.GetClientRect(owner, ct.byref(box))
    origin = wt.POINT()
    u.ClientToScreen(owner, ct.byref(origin))
    l, t, r, b = rect(hud)
    gap = origin.x + box.right - r
    dpi = u.GetDpiForWindow(owner)
    results[name] = {
        "screen": [u.GetSystemMetrics(i) for i in (0, 1)],
        "window": rect(owner),
        "card": [l, t, r, b],
        "gap": gap,
        "dpi": dpi,
        "port": samples[-1][1],
    }
    print(f"{name} {results[name]}")
    if save:
        save_window(name, owner)
    assert l >= origin.x and t >= origin.y and b <= origin.y + box.bottom
    assert gap >= round(56 * dpi / 96)
    return l, t, r, b


def drag(x, y, dx, dy):
    u.SetCursorPos(x, y)
    time.sleep(0.25)
    u.mouse_event(2, 0, 0, 0, 0)
    time.sleep(0.15)
    for i in range(1, 17):
        u.SetCursorPos(x + dx * i // 16, y + dy * i // 16)
        time.sleep(0.04)
    u.mouse_event(4, 0, 0, 0, 0)
    time.sleep(0.3)
    u.SetCursorPos(166, 610)


def resize_desktop(owner, hud):
    import pywintypes
    import win32api
    import win32con

    original = win32api.EnumDisplaySettings(None, win32con.ENUM_CURRENT_SETTINGS)
    modes = {}
    for i in range(500):
        try:
            m = win32api.EnumDisplaySettings(None, i)
        except pywintypes.error:
            break
        if m.BitsPerPel == 32:
            modes[(m.PelsWidth, m.PelsHeight)] = m
    log(f"Available display modes {list(modes)[:24]}")
    try:
        for w, h in [(1280, 720), (1366, 768), (1600, 900), (1920, 1080)]:
            if (w, h) in modes and win32api.ChangeDisplaySettings(modes[(w, h)], 0) == 0:
                time.sleep(1)
                u.MoveWindow(owner, 0, 0, w, h - 48, True)
                inspect(f"screen{w}", owner, hud)
        assert all(f"screen{w}" in results for w in (1280, 1366, 1600, 1920)), (
            "Display mode change failed"
        )
        w, h = (u.GetSystemMetrics(i) for i in (0, 1))
        u.MoveWindow(owner, 0, 0, w, h - 48, True)
        inspect("wide", owner, hud)
    finally:
        win32api.ChangeDisplaySettings(original, 0)
        time.sleep(1)
        u.MoveWindow(owner, 0, 0, 1024, 720, True)


def close(app):
    app.terminate()
    app.wait(10)
    time.sleep(1)


def type_key(*keys):
    for key in keys:
        u.keybd_event(key, 0, 0, 0)
    time.sleep(0.08)
    for key in reversed(keys):
        u.keybd_event(key, 0, 2, 0)
    time.sleep(0.35)


def verify_details(owner, card, destination, upper, lower):
    # Do not count a spinner, an empty ranking, or a stale CPU popup as a pass.
    # The measured heights include the header, divider and all data lines.
    x, y, right, bottom = rect(card)
    assert (right - x, bottom - y) == (282, 170), (rect(card), samples[-1])
    assert not reports and LOGINS in samples[-1][-1]
    top = "SSH Glass top processes"
    users = "SSH Glass login details"

    def visible(name):
        popup = u.FindWindowW("OxideGlassV1", name)
        return popup if popup and u.IsWindowVisible(popup) else None

    def leave():
        u.SetCursorPos(485, 520)
        time.sleep(0.35)
        assert not visible(top) and not visible(users)

    for name, dy, caption, metric, height, keys in [
        ("cpu", 42, top, "pc", 153, "defgh"),
        ("ram", 64, top, "pm", 153, "ijklm"),
        ("users", 153, users, None, 149, "nopqr"),
    ]:
        leave()
        click(485, 520)
        assert destination(keys[0]) is lower
        count = len(reports)
        point = (x + 28, y + dy)
        u.SetCursorPos(*point)
        for _ in range(60):
            tip = visible(caption)
            if tip:
                left, t, r, b = rect(tip)
                if b - t == height and r - left == 282:
                    break
            time.sleep(0.1)
        else:
            raise AssertionError((name, rect(tip) if tip else None, reports))
        if metric:
            assert reports[count:] and set(reports[count:]) == {metric}
        else:
            assert len(reports) == count
        assert u.GetForegroundWindow() == owner
        assert destination(keys[1]) is lower and visible(caption) == tip
        save_window(name, owner)
        # Keep the pointer stationary through another real poll and process
        # refresh. A passive tooltip must not start accepting keyboard input.
        polls, requests = len(samples), len(reports)
        end = time.monotonic() + 8
        while len(samples) == polls or (metric and len(reports) == requests):
            assert time.monotonic() < end, (name, polls, requests)
            assert u.GetForegroundWindow() == owner and visible(caption) == tip
            time.sleep(0.1)
        time.sleep(0.3)
        assert visible(caption) == tip
        if metric:
            assert set(reports[requests:]) == {metric}
        else:
            assert len(reports) == requests
        assert destination({"cpu": "s", "ram": "t", "users": "u"}[name]) is lower
        if metric == "pc":
            save_window("refreshed", owner)
        # A real click on the row must reach the top SSH terminal.
        click(*point)
        assert destination(keys[2]) is upper
        leave()
        click(485, 520)
        assert destination(keys[3]) is lower
        # Approach from the chart/value end too, then click through the
        # details popup itself, inside the upper pane above the splitter.
        u.SetCursorPos(x + 215, y + dy)
        time.sleep(1.1)
        tip = visible(caption)
        assert tip and rect(tip)[3] - rect(tip)[1] == height
        left, t, r, b = rect(tip)
        assert t + 20 < 350
        click(left + 50, t + 20, popup=tip)
        assert destination(keys[4]) is upper
        leave()
        log(f"PASS {name}: populated detail, focus retained, row and popup click-through, dismissed")
    log(f"SSH input received: upper={''.join(upper)} lower={''.join(lower)}")
    assert "".join(upper) == "xcfhkmpr" and "".join(lower) == "abdesgijtlnouq"


def split_hover(owner):
    def destination(key):
        type_key(ord(key.upper()))
        for _ in range(20):
            receivers = [stream for stream in shells if key in stream]
            if receivers:
                assert len(receivers) == 1, receivers
                return receivers[0]
            time.sleep(0.1)
        raise RuntimeError(f"No SSH terminal received {key!r}, keystrokes {shells!r}")

    click(485, 180)
    type_key(0x11, 0x10, ord("D"))  # Ctrl+Shift+D splits the SSH pane vertically.
    for _ in range(50):
        if title(owner) == "Loopback (2)":
            break
        time.sleep(0.2)
    time.sleep(3)
    assert title(owner) == "Loopback (2)", title(owner)
    # OxideTerm can open additional SSH shells for capability probes. Identify
    # each pane by an actual keystroke, independently of shell creation order.
    click(485, 180)
    upper = destination("x")
    click(485, 520)
    lower = destination("a")
    assert upper is not lower
    card = u.FindWindowW("OxideGlassV1", "SSH Glass")
    assert card and u.IsWindowVisible(card)
    x, y, r, _ = rect(card)
    assert y >= 100, "Card overlaps the split pane header"

    def details():
        tip = u.FindWindowW("OxideGlassV1", "SSH Glass disk details")
        return bool(tip and u.IsWindowVisible(tip))

    checks = {}
    for name, dx, dy in [
        ("bar", 186, 133),
        ("near", 186, 139),
        ("label", 39, 133),
        ("mount", 90, 133),
        ("percent", 254, 133),
    ]:
        u.SetCursorPos(485, 520)
        time.sleep(0.25)
        assert not details()
        u.SetCursorPos(x + round(dx * (r - x) / 282), y + round(dy * (r - x) / 282))
        time.sleep(0.75)
        checks[name] = details()
        assert u.GetForegroundWindow() == owner
    assert destination("b") is lower
    log(f"Disk hover with lower pane active {checks} keyboard {upper!r} {lower!r}")
    assert lower == ["a", "b"] and upper == ["x"], (upper, lower)
    assert all(checks.values()), checks
    # Clicking the bar should reach the upper terminal. Hover alone should not.
    assert details()
    save_window("split", owner)
    click(x + (r - x) * 186 // 282, y + (r - x) * 133 // 282)
    assert destination("c") is upper
    assert lower == ["a", "b"] and upper == ["x", "c"], (upper, lower)
    log("Click-through confirmed. Lower terminal received a and b, upper received c after click.")
    u.SetCursorPos(485, 520)
    if DETAILS:
        verify_details(owner, card, destination, upper, lower)


def guard_checks(config):
    # A protocol fixture isolates the capability check. The host itself
    # grants capabilities together when the user enables a native plugin.
    manifest = json.loads((PLUGIN / "plugin.json").read_bytes())
    required = manifest["permissions"]["capabilities"]

    def expect_rejection(identifier, permissions):
        kind = dict(type="activate", manifest={**manifest, "id": identifier}, permissions=permissions)
        request = dict(protocolVersion=1, requestId="test", payload=dict(requestId="test", kind=kind))
        run = subprocess.run([PLUGIN / manifest["runtime"]["entry"]],
                             input=(json.dumps(request) + "\n").encode(), capture_output=True,
                             timeout=8, check=True)
        result = json.loads(run.stdout)["payload"]["result"]
        assert result["status"] == "error" and result["error"]["code"] == "request_rejected"

    expect_rejection("io.github.oxide-hud", manifest["permissions"])
    for denied in required:
        expect_rejection(PLUGIN_ID, {"capabilities": [cap for cap in required if cap != denied]})
    log("Protocol checks: previous ID and each missing capability prevented activation.")
    app, owner, _ = launch(config, first=True, blocked=True)
    save_window("no-direct-consent", owner)
    close(app)
    log("An active terminal without visible proxy metadata required explicit direct SSH consent.")
    prefs = DATA / "plugin-config.json"
    data = json.loads(prefs.read_bytes())
    data.setdefault("storage", {})[PLUGIN_ID] = {"glassProfiles": {"hosts": {}, "autoDirect": True}}
    prefs.write_text(json.dumps(data))
    path = Path(os.environ["USERPROFILE"]) / ".ssh/config"
    with path.open("x", encoding="ascii") as f:
        f.write("Host ci-alias\n    HostName 127.0.0.1\n    ProxyJump gateway.invalid\n")
    app, _, _ = launch(config, blocked=True)
    close(app)
    # Only the disposable fixture changes. Keep the endpoint and identity.
    path.write_text("Host ci-alias\n    HostName 127.0.0.1\n", encoding="ascii")
    app, owner, hud = launch(config)
    assert sampler_starts and len(samples) >= 3 and u.IsWindowVisible(hud)
    save_window("direct", owner)
    close(app)
    log("ProxyJump alias blocked the monitoring stream. A direct session then sampled the same server.")


def local_import():
    # Stock 2.6.0 exposes a native preview but may leave the install pending.
    # Keep this diagnostic separate from the required directory lifecycle.
    app, hwnd = start_app()
    click(176, 661)
    manager(hwnd)
    click(649, 283)
    time.sleep(1.4)
    dialog = u.GetForegroundWindow()
    name = ct.create_unicode_buffer(128)
    u.GetClassNameW(dialog, name, len(name))
    assert name.value == "#32770", title(dialog)
    subprocess.run(["clip.exe"], input=str(ZIP).encode("ascii"), check=True)
    for modifier, letter in [(18, "N"), (17, "A"), (17, "V")]:
        type_key(modifier, ord(letter))
    type_key(13)
    time.sleep(2)
    save_window("preview", hwnd)
    assert not PLUGIN.exists() and not plugin_processes(app)
    click(890, 345)
    u.SetCursorPos(225, 619)
    for _ in range(30):
        if (PLUGIN / "bin/oxide-hud.exe").exists():
            break
        time.sleep(1)
    save_window("install", hwnd)
    before = PLUGIN.exists()
    close(app)
    app, hwnd = start_app()
    click(176, 661)
    manager(hwnd)
    save_window("restart", hwnd)
    after = (PLUGIN / "bin/oxide-hud.exe").exists()
    close(app)
    result = {"directory_after_install": before, "executable_after_restart": after}
    (OUT / "import.json").write_text(json.dumps(result))
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
        print(f"**OxideTerm {HOST} local ZIP import** — {result}", file=summary)
        if not after:
            print("Direct import failed. Use the directory installation.", file=summary)
            print("::warning title=Stock ZIP importer::No plugin installed after 30 s and restart")
    log(f"Native local ZIP import {result}")


def disconnect(app, owner, hud):
    # Neither path closes the monitoring socket or disables the plugin.
    assert LEGACY and len(streams) == len(sampler_starts) == 1
    # Extra probe shells may exist. Track the PTY which receives user input.
    click(427, 520)
    type_key(ord("Y"))
    for _ in range(20):
        if any("y" in received for received in terminals.copy().values()):
            break
        time.sleep(.1)
    (terminal,) = [pty for pty, received in terminals.copy().items() if "y" in received]
    (child,) = plugin_processes(app)
    save_window("connected", owner)
    if LINK_LOSS:
        # Abort only the terminal transport at the loopback server. Its tab
        # can remain visible. The monitoring login has a different socket.
        start = time.monotonic()
        link_drops[terminal]()
    else:
        # Middle click the tab and confirm in the stock close dialog.
        u.SetCursorPos(562, 46)
        time.sleep(.2)
        u.mouse_event(0x20, 0, 0, 0, 0)
        time.sleep(.08)
        u.mouse_event(0x40, 0, 0, 0, 0)
        time.sleep(.65)
        save_window("confirm-close", owner)
        start = time.monotonic()
        type_key(13)
    # Link-down detection belongs to the host and may require a keepalive cycle.
    for _ in range(250 if LINK_LOSS else 120):
        if terminal not in terminals and not streams and not u.IsWindowVisible(hud) and (LINK_LOSS or title(owner) != "Loopback"):
            break
        time.sleep(.1)
    elapsed = time.monotonic() - start
    action = "Link loss" if LINK_LOSS else "Close"
    log(f"{action} after {elapsed:.3f}s: title={title(owner)}, terminals={len(terminals)}, "
        f"streams={len(streams)}, HUD visible={bool(u.IsWindowVisible(hud))}")
    assert terminal not in terminals and (LINK_LOSS or title(owner) != "Loopback"), "SSH terminal did not close"
    assert not streams, "monitor connection survived terminal closure"
    assert not u.IsWindowVisible(hud)
    count = len(samples)
    time.sleep(11)
    assert app.poll() is None and child.is_running() and plugin_processes(app) == [child]
    assert len(samples) == count and len(sampler_starts) == 1 and not streams and terminal not in terminals
    assert not u.IsWindowVisible(u.FindWindowW("OxideGlassV1", "SSH Glass"))
    save_window("disconnected", owner)
    log(f"{HOST} terminal and sampler closed. No samples or reconnects for 11s, PID {child.pid} still live.")
    close(app)


def shutdown_state(app, tracked):
    def remaining():
        try:
            return sorted(p.name for p in PLUGIN.iterdir())[:12]
        except FileNotFoundError:
            return []
        except OSError as error:
            return [f"winerror={error.winerror}"]

    return dict(directory=PLUGIN.exists(), exe=(PLUGIN / "bin/oxide-hud.exe").exists(),
                entries=remaining(), streams=len(streams), children=[p.pid for p in plugin_processes(app)],
                live=[p.pid for p in tracked if p.is_running()],
                hud=bool(u.FindWindowW("OxideGlassV1", "SSH Glass")))


def await_shutdown(app, tracked, stage, removed=False, allow_residue=False):
    start = time.monotonic()
    history = []
    for _ in range(100):
        state = shutdown_state(app, tracked)
        if not history or history[-1]["state"] != state:
            history.append(dict(seconds=round(time.monotonic()-start, 3), state=state))
        if not any(state[k] for k in ("streams", "live", "children", "hud")) and state["directory"] != removed:
            break
        time.sleep(.1)
    (OUT / (stage + ".json")).write_text(json.dumps(history, indent=2))
    log(f"{HOST} {stage} tracked={[p.pid for p in tracked]} after {time.monotonic()-start:.3f}s {state}")
    assert not state["streams"], f"{stage} left SSH active"
    assert not state["children"] and not state["live"], f"{stage} left a process running"
    assert not state["hud"], f"{stage} left a HUD"
    if not allow_residue:
        assert state["directory"] != removed, f"{stage} directory mismatch {state}"
    return state


def verify_backend(app):
    (child,) = plugin_processes(app)
    (stream,) = streams.copy()
    version = stream.get_extra_info("client_version")
    system = Path(os.environ["SystemRoot"]) / "System32"
    children = child.children()
    clients = [p for p in children if p.name().lower() == "ssh.exe"]
    log(f"Backend requested={BACKEND}, observed={version}, ssh.exe={len(clients)}")
    assert Path(child.exe()).samefile(PLUGIN / "bin/oxide-hud.exe")
    assert Path(child.cwd()).samefile(system), child.cwd()
    if BACKEND == "builtin":
        assert "russh" in version and not clients, "Unexpected fallback"
    else:
        (client,) = clients
        assert "OpenSSH" in version and Path(client.exe()).samefile(system / "OpenSSH/ssh.exe")
        assert Path(client.cwd()).samefile(system), client.cwd()
    log(f"Verified {BACKEND} working directory outside plugin for HUD and {len(clients)} SSH children")
    return children + [child]


def config_state():
    return json.loads((DATA / "plugin-config.json").read_bytes())


def find_remove_button(before, after):
    # Error messages can wrap above the row. Match the unhovered trash icon
    # from this very window, never click the old location on a failed match.
    from math import sqrt

    x, y = REMOVE

    def patch(screen, cx, cy):
        return screen.crop((cx - 8, cy - 8, cx + 8, cy + 8)).tobytes()

    ref = patch(before.convert("L"), x, y)
    total = sum(ref)
    n = len(ref)
    var = n * sum(a*a for a in ref) - total**2
    assert var > 0, "No visible remove button before uninstall"
    screen = after.convert("L")

    def score(cx, cy):
        pixels = patch(screen, cx, cy)
        if max(pixels) - min(pixels) < 20:
            return 0
        s = sum(pixels)
        cov = n * sum(a*b for a, b in zip(ref, pixels)) - total*s
        return cov / sqrt(var * (n * sum(b*b for b in pixels) - s**2))

    best = max((score(cx, cy), cx, cy)
               for cy in range(y - 60, min(y + 180, screen.height - 8))
               for cx in range(x - 12, x + 13))
    correlation, cx, cy = best
    log(f"Remove button after failure at {(cx, cy)}, similarity={correlation:.3f}")
    assert correlation > .85, "Cannot reliably locate Remove after failure"
    return cx, cy


def direct_removal(app, owner, tracked):
    import win32con
    import win32file

    assert title(u.GetForegroundWindow()) == "Plugin Manager" and owner == u.GetForegroundWindow()
    before = ImageGrab.grab()
    with ExitStack() as stack:
        if FORCE_LOCK:
            # Deny deletion, not reads, of our isolated test directory and manifest.
            # Never touch a real installation or repair files between the clicks.
            for path in [PLUGIN, PLUGIN / "plugin.json"]:
                handle = win32file.CreateFile(
                    str(path), win32con.GENERIC_READ,
                    win32con.FILE_SHARE_READ | win32con.FILE_SHARE_WRITE, None,
                    win32con.OPEN_EXISTING, win32con.FILE_FLAG_BACKUP_SEMANTICS, None,
                )
                stack.callback(handle.Close)
        click(*REMOVE, settle=0)
        result = await_shutdown(app, tracked, "uninstall", removed=True, allow_residue=True)
        u.SetCursorPos(180, 610)
        time.sleep(.4)
        save_window("uninstall", owner)
        residue = result["directory"]
        log(f"First removal backend={BACKEND} forced_lock={FORCE_LOCK} residue={residue}")
        if FORCE_LOCK:
            assert residue, "The controlled sharing violation did not prevent removal"
        if not residue:
            return
        assert (PLUGIN / "plugin.json").is_file(), "Missing manifest after partial deletion"
        assert not config_state()["plugins"][PLUGIN_ID]["enabled"]
        if not FORCE_LOCK:
            print("::warning title=First removal failed::Plugin disabled, package still present. "
                  "Retrying in the same manager after shutdown.", flush=True)

    assert app.poll() is None and u.GetForegroundWindow() == owner and title(owner) == "Plugin Manager"
    assert not plugin_processes(app) and not streams
    button = find_remove_button(before, ImageGrab.grab())
    assert u.GetForegroundWindow() == owner
    click(*button, settle=0)
    try:
        await_shutdown(app, tracked, "retry", removed=True)
    finally:
        save_window("retry", owner)
    log(f"Retry removed {BACKEND} package in same app PID={app.pid}, forced_lock={FORCE_LOCK}")


def reinstall(config, original):
    # Do not seed plugin-config.json or connections.json again. Validate
    # OxideTerm's native approval separately from saved direct-SSH preferences.
    before = config_state()
    assert PLUGIN_ID not in before.get("plugins", {})
    prefs = before["storage"][PLUGIN_ID]["glassProfiles"]
    assert prefs["autoDirect"] is FORCE_LOCK
    assert prefs["hosts"]["Loopback"]["allowDirect"] is not FORCE_LOCK
    assert not PLUGIN.exists()
    with ZipFile(ZIP) as archive:
        archive.extractall(PLUGIN)
    starts = len(sampler_starts)
    samples.clear()
    app, hwnd = start_app()
    click(176, 661)
    time.sleep(1)
    click(427, 520)
    for _ in range(40):
        if terminals and title(hwnd) == "Loopback":
            break
        time.sleep(.25)
    assert terminals and title(hwnd) == "Loopback", title(hwnd)
    time.sleep(7)
    assert not plugin_processes(app) and not streams and not samples and len(sampler_starts) == starts
    entry = config_state().get("plugins", {}).get(PLUGIN_ID, {})
    assert not entry.get("approvedCapabilities")
    log(f"Reinstalled {BACKEND}: active terminal, no approval, zero samples or monitoring logins for 7s")
    manager(hwnd)
    save_window("reinstall-disabled", hwnd)
    click(*ENABLE)
    time.sleep(2)
    click(365, 46)
    for _ in range(60):
        if len(samples) >= 3 and streams:
            break
        time.sleep(.4)
    assert len(samples) >= 3 and len(sampler_starts) == starts + 1, (len(samples), len(sampler_starts)-starts)
    assert title(hwnd) == "Loopback" and samples[-1][1] == config["connections"][0]["port"]
    tracked = verify_backend(app)
    entry = config_state()["plugins"][PLUGIN_ID]
    assert entry["enabled"] and "runtime.process.trusted" in entry["approvedCapabilities"], entry
    assert config_state()["storage"][PLUGIN_ID]["glassProfiles"] == prefs
    save_window("reinstall-active", hwnd)
    manager(hwnd)
    click(*DISABLE)
    await_shutdown(app, tracked, "reinstall-disabled")
    assert all(p.read_bytes() == before for p, before in original.items())
    close(app)
    scope = "global" if FORCE_LOCK else "per-host"
    log(f"Reinstalled {BACKEND}: explicit re-enable restored {scope} direct SSH, three samples, keys unchanged")


def lifecycle(config, app, owner, hud):
    ssh = Path(os.environ["USERPROFILE"]) / ".ssh"
    original = {p: p.read_bytes() for p in [ssh / "id_ed25519", ssh / "known_hosts"]}
    inspect("live", owner, hud)
    assert len(streams) == 1 and len(samples) >= 3
    assert samples[-1][0] - samples[-2][0] >= 2.5
    manager(owner)
    (child,) = plugin_processes(app)
    tracked = child.children() + [child]
    save_window("before-remove", owner)
    if BACKEND:
        tracked = verify_backend(app)
        log(f"Before disable {[(p.pid, p.name()) for p in tracked]}")
    # Switching to the manager must not stop an active sample stream.
    count = len(samples)
    time.sleep(4)
    assert len(samples) > count
    click(*DISABLE)
    await_shutdown(app, tracked, "disabled")
    save_window("stopped", owner)
    click(*DISABLE)
    time.sleep(3)
    save_window("resumed", owner)
    (child,) = plugin_processes(app)
    tracked = child.children() + [child]
    # Re-establish a live HUD before uninstalling it via Plugin Manager.
    click(560 if LEGACY else 365, 46)
    for _ in range(48):
        if streams and title(owner) == "Loopback":
            break
        time.sleep(0.4)
    assert streams and title(owner) == "Loopback"
    manager(owner)
    if BACKEND:
        tracked = verify_backend(app)
    if LEGACY or (HOST == "2.6.0" and not DIRECT):
        # The stock remover does not join runtime deactivation before deletion.
        # Verify the process, its SSH children and the card are gone first.
        click(*DISABLE)
        await_shutdown(app, tracked, "before-uninstall")
        save_window("ready-to-remove", owner)
    else:
        assert streams and child.is_running()
    assert title(owner) == "Plugin Manager"
    log(f"Clicking Remove at {REMOVE}, active={child.is_running()}, streams={len(streams)}")
    if DIRECT:
        direct_removal(app, owner, tracked)
    else:
        click(*REMOVE, settle=0)
        try:
            await_shutdown(app, tracked, "uninstall", removed=True)
        finally:
            time.sleep(.4)
            save_window("uninstall", owner)
    click(560 if LEGACY else 365, 46)
    assert title(owner) == "Loopback"
    type_key(ord("Z"))
    time.sleep(1)
    assert any("z" in shell for shell in shells), "SSH terminal lost during uninstall"
    close(app)
    app, hwnd = start_app()
    click(176, 661)
    manager(hwnd)
    save_window("removed-restart", hwnd)
    assert not plugin_processes(app) and not streams and not PLUGIN.exists()
    assert not u.FindWindowW("OxideGlassV1", "SSH Glass")
    saved = json.loads((DATA / "connections.json").read_text(encoding="utf-8"))
    expected = config["connections"][0]
    assert any(all(c[k] == expected[k] for k in ("id", "name", "host", "username", "port"))
               for c in saved["connections"])
    assert all(p.read_bytes() == before for p, before in original.items())
    close(app)
    log(f"{HOST}: live SSH, disable, resume, uninstall and restart passed. Terminal, profile, key and trust file preserved.")
    if BACKEND:
        reinstall(config, original)


def test():
    from PIL import ImageChops

    if os.environ.get("GITHUB_ACTIONS") != "true" or not __debug__:
        raise RuntimeError("Run only on a fresh GitHub Actions desktop with assertions enabled")
    assert (width, height) == (1024, 768)
    assert not PLUGIN.exists()
    assert not any(
        (DATA / n).exists() for n in ("settings.json", "plugin-config.json", "connections.json")
    )
    DATA.mkdir(exist_ok=True)
    settings = {
        "version": 1,
        "general": {"language": "en", "autoCheckUpdates": False},
        "onboardingCompleted": True,
        "onboardingDisclaimerAccepted": True,
    }
    if LINK_LOSS:
        # An intentional reconnect creates a new eligible session.
        settings["reconnect"] = {"enabled": False, "maxAttempts": 5,
                                 "baseDelayMs": 1000, "maxDelayMs": 15000}
    (DATA / "settings.json").write_text(json.dumps({"version": 1, "settings": settings}))
    if "--import" in sys.argv:
        local_import()
        return
    config = setup_endpoint()
    if DETAILS:
        host = {key: config["connections"][0][key] for key in ("host", "port", "username")}
        host.update(showUsers=True, showCpuTop=True, showRamTop=True)
        profile = {"hosts": {"Loopback": host}, "opacity": 65}
        storage = {"io.github.oxide-hud": {"glassProfiles": profile}}
        fixture = json.dumps({"version": 1, "storage": storage}).encode()
        migrated = subprocess.check_output(["node", "migration/check.mjs", "--fixture"], input=fixture)
        assert json.loads(migrated)["storage"][PLUGIN_ID]["glassProfiles"] == profile
        data = json.loads(migrated)
        data["storage"][PLUGIN_ID]["glassProfiles"]["hosts"]["Loopback"]["allowDirect"] = True
        (DATA / "plugin-config.json").write_text(json.dumps(data))
        log("Loaded old-ID detail preferences through the offline migration tool.")
    with ZipFile(ZIP) as archive:
        assert json.loads(archive.read("plugin.json"))["id"] == PLUGIN_ID
        archive.extractall(PLUGIN)
    if "--guards" in sys.argv:
        guard_checks(config)
        return
    if "--resilience" in sys.argv:
        from resilience import exercise
        exercise(PLUGIN, config, streams, samples, sampler_starts, incomplete, log)
        return
    if not DETAILS:
        # This independent fixture simulates the user's one-time opt-in.
        prefs = {"hosts": {}, "autoDirect": True}
        if BACKEND:
            endpoint = {k: config["connections"][0][k] for k in ("host", "username", "port")}
            prefs = {"hosts": {"Loopback": dict(endpoint, builtInSsh=BACKEND == "builtin",
                                                 allowDirect=not FORCE_LOCK)}, "autoDirect": FORCE_LOCK}
        (DATA / "plugin-config.json").write_text(json.dumps({
            "version": 1, "storage": {PLUGIN_ID: {"glassProfiles": prefs}}
        }))
    app, owner, hud = launch(config, True)
    if "--disconnect" in sys.argv or LINK_LOSS:
        disconnect(app, owner, hud)
        return
    if "--lifecycle" in sys.argv or DIRECT:
        lifecycle(config, app, owner, hud)
        return
    split_hover(owner)
    close(app)
    if DETAILS:
        return
    app, owner, hud = launch(config)
    original = inspect("default", owner, hud)
    u.MoveWindow(owner, 48, 52, 840, 586, True)
    inspect("compact", owner, hud)
    resize_desktop(owner, hud)
    assert inspect("back", owner, hud, False) == original
    l, t, r, b = original
    drag(r - 25, t + 17, -130, 171)
    moved = inspect("moved", owner, hud)
    assert abs(moved[0] - l + 130) < 3 and abs(moved[1] - t - 171) < 3
    drag(moved[0] + 7, moved[3] - 6, -88, 45)
    custom = inspect("resized", owner, hud)
    assert custom[2] - custom[0] >= r - l + 80 and custom[1:3] == moved[1:3]
    a = ImageGrab.grab(include_layered_windows=True).crop(custom)
    count = len(samples)
    time.sleep(7)
    assert len(samples) >= count + 2 and rect(hud) == custom
    diff = ImageChops.difference(a, ImageGrab.grab(include_layered_windows=True).crop(custom))
    assert diff.crop((66, 45, 182, 148)).getbbox() and diff.crop((210, 45, 350, 148)).getbbox()
    (OUT / "polls.json").write_text(json.dumps(samples, indent=2))
    close(app)
    app, owner, hud = launch(config)
    assert inspect("restored", owner, hud) == custom
    close(app)
    # Same profile name and account, new endpoint. Nothing else changes.
    config["connections"][0]["port"] += 1
    app, owner, hud = launch(config)
    assert inspect("other", owner, hud) == original
    drag(l + 7, b - 6, 52, -26)
    smaller = inspect("smaller", owner, hud)
    assert smaller[2] - smaller[0] == 230
    drag(smaller[2] - 25, smaller[1] + 17, 50, 92)
    second = inspect("limit", owner, hud)
    assert second[2] == original[2] and second[1] > original[1]
    time.sleep(3)
    close(app)
    app, owner, hud = launch(config)
    assert inspect("second", owner, hud) == second
    u.SetCursorPos(second[2] - 21, second[1] + 14)
    time.sleep(0.2)
    u.mouse_event(8, 0, 0, 0, 0)
    time.sleep(0.1)
    u.mouse_event(16, 0, 0, 0, 0)
    u.SetCursorPos(166, 610)
    assert inspect("reset", owner, hud) == original
    time.sleep(3)
    close(app)
    config["connections"][0]["port"] -= 1
    app, owner, hud = launch(config)
    assert inspect("again", owner, hud) == custom
    close(app)
    log(
        "PASS: split hover, click-through, toolbar clearance, move, resize, live polls, restart, port isolation and reset"
    )


def summarize(layouts):
    if not layouts:
        return
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
        print(f"### Measured card layout in installed OxideTerm {HOST}", file=summary)
        print("| Stage | SSH port | Display | Window | Card (x, y, w, h) | Right margin |", file=summary)
        print("| --- | --- | --- | --- | --- | --- |", file=summary)
        for k, d in layouts.items():
            x, y, r, b = d["card"]
            a, t, c, e = d["window"]
            w, h = d["screen"]
            print(
                f"| {k} | {d['port']} | {w} × {h} | {c - a} × {e - t} | {x}, {y}, {r - x}, {b - y} | {d['gap']} px |",
                file=summary,
            )


if __name__ == "__main__":
    try:
        test()
    except Exception:
        log(traceback.format_exc()[-1300:].replace("\n", " / "))
        active = u.GetForegroundWindow()
        if title(active) in {"Loopback", "Loopback (2)", "OxideTerm", "Plugin Manager"}:
            save_window("error", active)
        raise
    finally:
        for i in range(0, len(observations), 3):
            group = "%0A".join(item.replace("%", "%25") for item in observations[i:i+3])
            print(f"::notice title=Test::{group}", flush=True)
        if LEGACY:
            import tempfile

            for trace in Path(tempfile.gettempdir()).glob("glass-*.timing"):
                events = trace.read_text().splitlines()
                log("Legacy timing in ms (A activate, L layout, T tree, C recheck, R reply, "
                    "E other, suffix active count) " + " ".join(events[:80]))
        (OUT / "layout.json").write_text(json.dumps(results, indent=2))
        summarize(results)
