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

from PIL import ImageGrab

ROOT = Path.cwd()
DATA = Path(os.environ["APPDATA"]) / "OxideTerm"
EXE = Path(os.environ["LOCALAPPDATA"]) / "Programs/OxideTerm/oxideterm-native.exe"
ZIP = ROOT / "SSH-Glass-0.2.20-Windows-x64.zip"
OUT = ROOT / "evidence"
OUT.mkdir(exist_ok=True)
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


def capture(name):
    time.sleep(1.2)
    h = u.GetForegroundWindow()
    img = ImageGrab.grab(include_layered_windows=True)
    img.save(OUT / (name + ".png"))
    buf = io.BytesIO()
    img = img.crop((8, 8, 1016, 712))
    img.thumbnail((760, 560))
    img.quantize(28).save(buf, format="PNG", optimize=True)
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


def test():
    log(f"Desktop {width}x{height}")
    DATA.mkdir(exist_ok=True)
    settings = dict(version=1, general=dict(language="en", autoCheckUpdates=False),
                    onboardingCompleted=True, onboardingDisclaimerAccepted=True)
    (DATA / 'settings.json').write_text(json.dumps(dict(version=1, settings=settings)))
    app = subprocess.Popen([EXE])
    time.sleep(7)
    if app.poll() is not None:
        raise RuntimeError(f"Exit {app.returncode}")
    h = u.GetForegroundWindow()
    if title(h) == "OxideTerm":
        u.MoveWindow(h, 0, 0, min(width, 1152), min(height-44, 720), True)
    time.sleep(1)
    if title(h) == "OxideTerm":
        click(176, 661)
        time.sleep(1)
        click(29, 172)
        u.SetCursorPos(16, 614)
        capture('manager')


if __name__ == "__main__":
    try:
        test()
    except Exception:
        log(traceback.format_exc()[-1200:].replace('\n', ' / '))
        raise
