"""Replay the pre-2.2.5 frozen API resolver against an actual plugin process."""
import json
import os
from pathlib import Path
import queue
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

        def drive(label, snapshot, event=None, hold=False):
            nonlocal schema, subscription
            if event is None:
                kind = dict(type="activate", manifest=manifest, permissions=manifest["permissions"])
            else:
                kind = dict(type="sendEvent", event=dict(name=event, payload={}))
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
                    assert calls.count("getTree") == 1, (label, calls)
                    assert calls.count("emit") == int(event != check), (label, calls)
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
            drive("opening", pending, "ui.layoutChanged")
            drive("opened", [node], check)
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
            drive("manual", [], "ui.event")
            assert "Connect a Linux SSH host" in schema
            drive("manual-check", [], check)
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
