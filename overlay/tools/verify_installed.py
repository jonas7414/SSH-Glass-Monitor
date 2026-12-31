"""Exercise the actual installed x64 application on a disposable Windows runner."""
import base64
import ctypes as ct
from ctypes import wintypes as wt
import io
import json
import os
from pathlib import Path
import subprocess
import time
import traceback
from zipfile import ZipFile

from PIL import ImageGrab

ROOT = Path.cwd()
DATA = Path(os.environ["APPDATA"]) / "OxideTerm"
EXE = Path(os.environ["LOCALAPPDATA"]) / "Programs/OxideTerm/oxideterm-native.exe"
ZIP = ROOT / "SSH-Glass-0.2.20-Windows-x64.zip"
OUT = ROOT / "evidence"
OUT.mkdir(exist_ok=True)
PLUGIN = DATA / "plugins/io.github.oxide-hud"
DIRECT = os.environ['METHOD'] == 'direct'
u = ct.windll.user32
u.SetProcessDPIAware()
u.GetForegroundWindow.restype = wt.HWND
u.GetWindowTextW.argtypes = (wt.HWND, wt.LPWSTR, ct.c_int)
width, height = u.GetSystemMetrics(0), u.GetSystemMetrics(1)


def log(message):
    print(f"::notice title=Test::{message}", flush=True)


def title(h):
    text = ct.create_unicode_buffer(256)
    u.GetWindowTextW(h, text, len(text))
    return text.value


def rect(h):
    r = wt.RECT()
    u.GetWindowRect(h, ct.byref(r))
    return (r.left, r.top, r.right, r.bottom)


def capture(name, box=(302, 213, 978, 704)):
    time.sleep(1.2)
    h = u.GetForegroundWindow()
    img = ImageGrab.grab(include_layered_windows=True)
    img.save(OUT / (name + ".png"))
    buf = io.BytesIO()
    img = img.crop(box)
    img.thumbnail((760, 560))
    img.quantize(48).save(buf, format="PNG", optimize=True)
    log(f"{name} {title(h)} {rect(h)}")
    data = base64.b64encode(buf.getvalue()).decode()
    for i in range(0, len(data), 3984):
        print(f"::notice title=Screen-{name}-{i}::{data[i:i+3984]}", flush=True)


def click(x, y):
    u.SetCursorPos(x, y)
    time.sleep(.18)
    u.mouse_event(2, 0, 0, 0, 0)
    time.sleep(.08)
    u.mouse_event(4, 0, 0, 0, 0)
    time.sleep(.4)


samples = []


def setup_endpoint():
    # Both real clients use a throwaway identity on a clean hosted runner.
    import asyncssh
    import asyncio
    import psutil
    import threading
    import uuid

    profile = Path(os.environ["USERPROFILE"]) / ".ssh"
    profile.mkdir(exist_ok=True)
    key = profile / "id_ed25519"
    if key.exists():
        raise RuntimeError("Expected a fresh runner without a client identity")
    client = asyncssh.generate_private_key("ssh-ed25519")
    client.write_private_key(key)
    public = profile / "id_ed25519.pub"
    client.write_public_key(public)
    server = asyncssh.generate_private_key("ssh-ed25519")
    ready = threading.Event()
    script = (ROOT / "overlay/src/sample.sh").read_text().strip()
    port = 22983
    addr = "127.0.0.1"
    with (profile / "known_hosts").open("ab") as dest:
        dest.write(f"[{addr}]:{port} ".encode() + server.export_public_key())

    async def respond(process):
        if not process.command:
            process.stdout.write("Windows CI  |  SSH connection established\r\n"
                                 "Monitoring live host counters over loopback SSH\r\n\r\n"
                                 "monitor@loopback $ ")
            await process.stdin.read()
            return
        # Reject unrelated commands. The Windows runner provides the same
        # counter format as Linux /proc and df, measured at every real poll.
        if process.command.replace("\r", "").strip() != script:
            process.exit(1)
            return
        async for tick in process.stdin:
            if tick.strip():
                break
            cpu = psutil.cpu_times()
            total = round((cpu.user + cpu.system + cpu.idle) * 1000)
            idle = round(cpu.idle * 1000)
            mem = psutil.virtual_memory()
            net = psutil.net_io_counters()
            disk = psutil.disk_usage(EXE.anchor)
            sample = (f"C {total} {idle}\nM {mem.total // 1024} {mem.available // 1024}\n"
                      f"N {net.bytes_recv} {net.bytes_sent}\nT {time.time()-psutil.boot_time():.1f}\n"
                      f"D {round(disk.percent)}% {disk.total//1024} {disk.used//1024} {disk.free//1024} /\nEND\n")
            process.stdout.write(sample)
            samples.append((time.monotonic(), sample))

    async def listen():
        listener = await asyncssh.listen(addr, port, server_host_keys=[server],
                                         authorized_client_keys=str(public),
                                         process_factory=respond)
        ready.set()
        await listener.wait_closed()

    threading.Thread(target=asyncio.run, args=(listen(),), daemon=True).start()
    assert ready.wait(8), "SSH server unavailable"
    uid = str(uuid.uuid4())
    stamp = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    profile_data = dict(id=uid, version=1, name="Loopback", host=addr, port=port,
                        username="monitor", auth=dict(type="key", key_path=str(key),
                                                      has_passphrase=False),
                        options=dict(keep_alive_interval=0, compression=False,
                                     agent_forwarding=False, ssh_algorithms={}),
                        created_at=stamp, updated_at=stamp, last_used_at=stamp)
    (DATA / "connections.json").write_text(json.dumps(dict(
        version=1, connections=[profile_data], groups=[], recent=[uid])))


def key(vk):
    u.keybd_event(vk, 0, 0, 0)
    time.sleep(.04)
    u.keybd_event(vk, 0, 2, 0)


def select_zip():
    time.sleep(1.4)
    dialog = u.GetForegroundWindow()
    name = ct.create_unicode_buffer(128)
    u.GetClassNameW(dialog, name, len(name))
    if name.value != '#32770':
        raise RuntimeError(f"Native file picker missing: {title(dialog)}")
    subprocess.run(['clip.exe'], input=str(ZIP).encode('ascii'), check=True)
    # Focus the filename field of the native Windows file picker.
    for modifier, letter in [(18, 'N'), (17, 'A'), (17, 'V')]:
        u.keybd_event(modifier, 0, 0, 0)
        key(ord(letter))
        u.keybd_event(modifier, 0, 2, 0)
        time.sleep(.16)
    key(13)
    time.sleep(2)


def check_hud(app):
    from PIL import ImageChops

    u.FindWindowW.argtypes = (wt.LPCWSTR, wt.LPCWSTR)
    u.FindWindowW.restype = wt.HWND
    images = []
    positions = []
    times = []
    for name, minimum in (("first", 5), ("later", 17)):
        limit = time.monotonic() + 55
        while time.monotonic() < limit:
            h = u.FindWindowW("OxideGlassV1", "SSH Glass")
            if len(samples) >= minimum and h and u.IsWindowVisible(h):
                break
            time.sleep(.25)
        else:
            capture('timeout', (0, 0, 1024, 715))
            raise RuntimeError(f"Visible HUD missing or samples stopped at {len(samples)}")
        time.sleep(.75)
        bounds = rect(h)
        pid = wt.DWORD()
        u.GetWindowThreadProcessId(h, ct.byref(pid))
        import psutil
        hud = psutil.Process(pid.value)
        assert Path(hud.exe()).samefile(PLUGIN / "bin/oxide-hud.exe")
        assert hud.ppid() == app.pid
        assert title(u.GetForegroundWindow()) == "Loopback"
        img = ImageGrab.grab(include_layered_windows=True)
        times.append(time.monotonic())
        img.save(OUT / f"{name}.png")
        if name == "later":
            # A lossless full-window copy for the workflow check.
            img.crop((0, 0, 1024, 720)).save(OUT / "window.webp", lossless=True, method=6)
        panel = img.crop(bounds)
        panel.save(OUT / f"{name}Card.png")
        images.append(panel)
        positions.append(bounds)
    assert positions[0] == positions[1]
    assert images[0].width == 282
    diff = ImageChops.difference(*images)
    value = diff.crop((44, 31, 144, 118)).getbbox()
    chart = diff.crop((160, 31, 270, 118)).getbbox()
    assert value and chart, "No change in readings or chart"
    gaps = [round(b[0]-a[0], 2) for a, b in zip(samples, samples[1:])]
    log(f"Live HUD {positions[0]}, sample gaps {gaps}, numeric changes {value}, chart changes {chart}")
    elapsed = times[1] - times[0]
    log(f"Frames {elapsed:.2f} s apart. {len(samples)} SSH polls.")
    assert 30 < elapsed < 46
    summary(f"**Directory installation passed.** The released executable rendered a fixed-position overlay. "
            f"Both values and charts changed over {elapsed:.2f} seconds. "
            f"The local SSH endpoint returned live Windows counters for {len(samples)} polls.")
    (OUT / 'polls.json').write_text(json.dumps(samples, indent=2))


def state():
    path = DATA / "plugin-config.json"
    config = json.loads(path.read_text()) if path.exists() else {}
    return dict(directory=PLUGIN.exists(), manifest=(PLUGIN / 'plugin.json').is_file(),
                binary=(PLUGIN / 'bin/oxide-hud.exe').is_file(),
                registered="io.github.oxide-hud" in config.get("plugins", {}))


def launch():
    app = subprocess.Popen([EXE])
    time.sleep(7)
    if app.poll() is not None:
        raise RuntimeError(f"Exit {app.returncode}")
    h = u.GetForegroundWindow()
    if title(h) != "OxideTerm":
        raise RuntimeError("No foreground OxideTerm window")
    u.MoveWindow(h, 0, 0, 1024, 720, True)
    time.sleep(1)
    return app


def open_manager():
    click(29, 194)
    u.SetCursorPos(230, 645)
    time.sleep(1)
    assert title(u.GetForegroundWindow()) == "Plugin Manager"


def import_test(app):
    assert not any(state().values())
    click(649, 283)
    select_zip()
    u.SetCursorPos(230, 645)
    capture('preview')
    click(890, 345)
    u.SetCursorPos(225, 619)
    for _ in range(30):
        if (PLUGIN / "bin/oxide-hud.exe").exists():
            break
        time.sleep(1)
    capture('install')
    before = state()
    log(f"After Install: {before}")
    # The stalled installer has no cancel action. Restart only this runner's
    # disposable OxideTerm instance to check for a persistent installation.
    app.terminate()
    app.wait(10)
    time.sleep(1)
    launch()
    open_manager()
    capture('restart')
    after = state()
    log(f"After restart: {after}")
    (OUT / 'install.json').write_text(json.dumps(dict(before=before, after=after), indent=2))
    if all(after.values()):
        summary("ZIP import completed and survived restart.")
    elif not any(before.values()) and not any(after.values()):
        message = "ZIP import did not install the plugin after 30 seconds or after restart."
        print("::warning title=OxideTerm 2.6.0 local ZIP import::" + message)
        summary("**Direct installation failed.** " + message + " See preview, install and restart screenshots.")
    else:
        raise RuntimeError(f"Partial installation: {before} / {after}")


def summary(message):
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as out:
        print(message, file=out)


def test():
    if os.environ.get("GITHUB_ACTIONS") != "true" or (width, height) != (1024, 768):
        raise RuntimeError("Requires a clean 1024x768 hosted Windows desktop")
    if any((DATA / name).exists() for name in ("settings.json", "connections.json", "plugin-config.json")):
        raise RuntimeError("Refusing to overwrite existing user data")
    DATA.mkdir(exist_ok=True)
    settings = dict(version=1, general=dict(language="en", autoCheckUpdates=False),
                    onboardingCompleted=True, onboardingDisclaimerAccepted=True)
    (DATA / 'settings.json').write_text(json.dumps(dict(version=1, settings=settings)))
    setup_endpoint()
    assert not PLUGIN.exists(), "Test requires an empty plugin directory"
    if not DIRECT:
        with ZipFile(ZIP) as archive:
            archive.extractall(PLUGIN)
    app = launch()
    click(176, 661)  # Skip the 2.0 migration tour.
    time.sleep(1)
    open_manager()
    if DIRECT:
        import_test(app)
        return
    # Use the native power button to grant permissions on this clean runner.
    click(892, 439)
    u.SetCursorPos(225, 619)
    time.sleep(2)
    assert all(state().values())
    capture('enabled', (270, 100, 985, 647))
    click(442, 46)
    time.sleep(1)
    assert title(u.GetForegroundWindow()) == "OxideTerm"
    click(427, 520)  # Open the saved loopback connection.
    u.SetCursorPos(151, 605)
    check_hud(app)


if __name__ == "__main__":
    try:
        test()
    except Exception:
        log(traceback.format_exc()[-1200:].replace('\n', ' / '))
        raise
