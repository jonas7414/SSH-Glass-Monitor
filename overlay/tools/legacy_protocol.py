"""Replay the pre-2.2.5 frozen API resolver against an actual plugin process."""
import json
import os
from pathlib import Path
import queue
import statistics
import subprocess
import sys
import tempfile
import threading
import time


def exercise(binary, manifest, node, log, update=lambda: None, live=None):
    # In the desktop fixture, use real SSH. Linux only checks the published form.
    check = "plugin." + manifest["id"] + ":recheck"
    with tempfile.TemporaryDirectory() as home:
        proc = subprocess.Popen([binary], env=dict(os.environ, LOCALAPPDATA=home),
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                text=True, encoding="utf-8")
        messages = queue.Queue()

        def read():
            for line in proc.stdout:
                messages.put(json.loads(line)["payload"])

        threading.Thread(target=read, daemon=True).start()
        schema = ""
        transitions = []
        subscription = False

        def send(i, **data):
            payload = dict(requestId=i, **data)
            proc.stdin.write(json.dumps(dict(protocolVersion=1, requestId=i, payload=payload)) + "\n")
            proc.stdin.flush()

        def respond(i, value):
            send(i, result=dict(status="ok", value=value))

        elapsed = {}

        def drive(label, snapshot, event=None, hold=False, *, payload=None, expected=(1, 1)):
            nonlocal schema, subscription
            if event is None:
                kind = dict(type="activate", manifest=manifest, permissions=manifest["permissions"])
            else:
                kind = dict(type="sendEvent", event=dict(name=event, payload={} if payload is None else payload))
            begin = time.monotonic()
            send(label, kind=kind)
            calls = []
            delayed = None
            deadline = time.monotonic() + 6
            while time.monotonic() < deadline:
                update()
                try:
                    frame = messages.get(timeout=.05)
                except queue.Empty:
                    continue
                i = frame.get("requestId")
                if "result" in frame:
                    assert i == label and frame["result"]["status"] == "ok", frame
                    elapsed[label] = (time.monotonic() - begin) * 1000
                    counts = (calls.count("getTree"), calls.count("emit"))
                    assert counts == ((1, 0) if event == check else expected), (label, calls)
                    transitions.append(label)
                    return delayed
                reg = frame.get("registration", {})
                if reg.get("kind") == "tab":
                    schema = json.dumps(reg["metadata"]["schema"])
                if reg.get("kind") == "event-subscription" and reg["metadata"]["event"] == check:
                    subscription = True
                if frame.get("type") != "callHostApi":
                    continue
                method = frame["method"]
                calls.append(method)
                if method == "emit":
                    assert frame["namespace"] == "events" and frame["args"] == {"name": "recheck"}
                if hold and method == "getTree":
                    delayed = i
                    continue
                respond(i, {"getTree": snapshot, "getVersion": "2.0.13", "getTokens": {},
                            "get": {"hosts": {}, "autoDirect": live is not None},
                            "emit": {"emitted": True}}[method])
            raise AssertionError(f"Missing response for {label}")

        def wait_for(condition, timeout):
            deadline = time.monotonic() + timeout
            while not condition():
                update()
                assert proc.poll() is None and time.monotonic() < deadline, transitions
                time.sleep(.04)

        try:
            pending = [dict(node, terminalIds=[], connectionState="connected")]
            drive("activation", pending)
            assert subscription
            drive("activated-check", pending, check)
            # The terminal becomes active between capturing layout and applying
            # the effects. No sessions.treeChanged, even after a second tick.
            # Freeze each snapshot at dispatch. A premature callback still
            # sees the pending node and the test cannot get its first sample.
            ready_at = time.monotonic() + .18
            drive("opening", pending, "ui.layoutChanged", payload=dict(tabCount=1))
            drive("opened", [node] if time.monotonic() >= ready_at else pending, check)
            assert elapsed["opening"] >= 180, elapsed
            if live:
                streams, samples, starts = live
                wait_for(lambda: len(samples) >= 3 and len(streams) == 1, 14)
            # The last tab disappears in the same gap. Drain the previous tab
            # form and deliver an obsolete nonempty reply after the empty one.
            old = drive("old", [node], "ui.layoutChanged", hold=True)
            assert old and "Refresh sessions" in schema and "Loopback" in schema
            drive("closing", [node], check)
            drive("last-layout", [node], "ui.layoutChanged")
            drive("closed", [], check)
            respond(old, [node])
            if live:
                wait_for(lambda: not streams, 4)
                before = len(samples)
                until = time.monotonic() + 7
                wait_for(lambda: time.monotonic() > until, 9)
                assert len(samples) == before and len(starts) == 1 and not streams
            control = dict(surfaceKind="tab", surfaceId="glass-settings", type="click",
                           controlId="refreshSessions")
            drive("manual", [], "ui.event", payload=control, expected=(1, 0))
            assert "Connect a Linux SSH host" in schema
            for i in range(30):
                drive(f"edit-{i}", [], "ui.event", payload=dict(control, type="change",
                      controlId="opacity", value=65), expected=(0, 0))
            drive("theme", [], "app.themeChanged", expected=(0, 0))
            drive("burst", [], "ui.layoutChanged", payload=dict(tabCount=1))
            drive("burst-tree", [], "sessions.treeChanged", payload=[], expected=(0, 0))
            drive("burst-check", [], check)

            # Space trials beyond the 600 ms burst guard so it cannot hide a delay.
            layout, idle = [], []
            for i in range(6):
                time.sleep(.65)
                drive("layout", [], "ui.layoutChanged", payload=dict(tabCount=i+2))
                layout.append(elapsed["layout"])
                drive("layout-check", pending, check)
                drive("idle", pending, "sessions.treeChanged", payload=pending, expected=(0, 1))
                idle.append(elapsed["idle"])
                drive("idle-check", [], check)
            for group, values in [("non-SSH layout", layout), ("unchanged connected", idle)]:
                log(f"Legacy {group} ACK ms, n={len(values)}, median={statistics.median(values):.2f}, "
                    f"max={max(values):.2f}, >=150ms={sum(t >= 150 for t in values)}")
                assert statistics.median(values) < 100 and sum(t >= 150 for t in values) <= 1, values
            log("Legacy controls: 30 edits with no tree calls or rechecks, one manual query, "
                "one callback for overlapping layout and tree events.")
            log("Legacy frozen snapshots: recovered first session and last disconnect without tree events. "
                "Ignored stale response. No recursive recheck.")
        finally:
            proc.stdin.close()
            assert proc.wait(timeout=6) == 0


if __name__ == "__main__":
    manifest = json.loads(Path("plugin.json").read_bytes())
    node = dict(label="Loopback", id="node", connectionId="connection", parentId=None,
                connectionState="active", terminalIds=["one"], username="test", port=22, host="lab.invalid")
    exercise(sys.argv[1], manifest, node, print)
