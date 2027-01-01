"""Check the offline file and copy in a clean Windows browser with synthetic preferences."""

import copy
import json
import sys
import traceback
from pathlib import Path

from playwright.sync_api import sync_playwright

def report_error(kind, error, trace):
    # Keep the failing assertion visible even if the runner log expires.
    last = traceback.extract_tb(trace)[-1]
    message = f"{kind.__name__} at {last.filename}:{last.lineno} {last.line} {error}"
    print("::error title=Edge migration::" + " ".join(message.splitlines())[:500].replace("%", "%25"))
    sys.__excepthook__(kind, error, trace)


sys.excepthook = report_error
out = Path("evidence")
out.mkdir(exist_ok=True)
(downloaded,) = Path("dist").glob("SSH-Glass-*-Migrate.html")
assert downloaded.read_bytes() == Path("migration/SSH-Glass-Migrate.html").read_bytes()
where = downloaded.resolve().as_uri()
old = "io.github.oxide-hud"
new = "io.github.ssh-glass-monitor"
config = {
    "version": 1,
    "plugins": {old: {"enabled": False, "approvedCapabilities": ["ui.write"]}},
    "storage": {
        old: {
            "glassProfiles": {
                "hosts": {"中文": {"host": "localhost", "username": "demo", "port": 22,
                                 "pollSeconds": 3, "mount": "/home"}},
                "stopped": {"lab": True},
                "opacity": 75,
                "placements": [],
            }
        },
        "other": {"preserve": True, "prefs": {"storage": {"theme": "dark"}}},
    },
}


def choose(conf, name="plugin-config.json"):
    page.locator("#file").set_input_files(
        {
            "name": name,
            "mimeType": "application/json",
            "buffer": json.dumps(conf).encode(),
        }
    )
    page.wait_for_function('!document.querySelector("#file").disabled')
    return page.locator("#status").inner_text()


with sync_playwright() as pw:
    browser = pw.chromium.launch(channel="msedge", headless=True)
    page = browser.new_page(
        locale="zh-TW", viewport={"width": 780, "height": 810}, accept_downloads=True
    )
    requests = []
    page.on("request", lambda r: requests.append(r.url))
    page.goto(where)
    assert "副本已備妥" in choose(config)
    page.screenshot(path=str(out / "migration.png"), full_page=True)
    with page.expect_download() as dl:
        page.locator("#save").click()
    download = dl.value
    assert download.failure() is None, download.failure()
    assert download.suggested_filename == "plugin-config.json", download.suggested_filename
    data = json.loads(Path(download.path()).read_bytes())
    assert data["storage"][new] == config["storage"][old]
    assert "未覆寫" in choose(data) and not page.locator("#save").is_visible()
    del data["storage"][new]
    assert data == config
    assert "未產生" in choose(config, "other.json")
    page.locator("#language").click()
    assert "Unsupported" in page.locator("#status").inner_text()
    assert "No saved" in choose({"version": 1, "storage": {}})
    for invalid in [dict(plugins=[]), dict(settings=[]), dict(plugins={"other": {"enabled": "no"}})]:
        assert "Unsupported" in choose({**config, **invalid})
        assert not page.locator("#save").is_visible()
    for host in ({}, dict(config["storage"][old]["glassProfiles"]["hosts"]["中文"], mount=[])):
        broken = copy.deepcopy(config)
        broken["storage"][old]["glassProfiles"]["hosts"]["中文"] = host
        assert "Unsupported" in choose(broken) and not page.locator("#save").is_visible()
    oversized = copy.deepcopy(config)
    oversized["storage"][old]["glassProfiles"]["notes"] = "字" * 90000
    assert "256 KiB" in choose(oversized) and not page.locator("#save").is_visible()
    print("::notice title=Migration::Edge rejected invalid endpoints, non-string mounts and oversized UTF-8 data.")
    config["plugins"][old]["enabled"] = True
    assert "Disable the old" in choose(config)
    assert all(url.startswith(("file:", "blob:")) for url in requests)
    print(
        "PASS Edge offline file input, download, Traditional Chinese and English. No external requests."
    )
    print(
        "PASS Old profile, stop list and layout copied. Unrelated data and approval state unchanged."
    )
    print(
        "PASS Existing new data, enabled old plugin, missing settings and wrong filename blocked."
    )
    browser.close()
    print(
        "::notice title=Test::Edge migrated a synthetic profile offline, kept permissions isolated, "
        "rejected collisions and did not contact any external URLs."
    )
