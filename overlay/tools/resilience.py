"""Run the packaged Windows EXE against real loopback SSH and a fault-injecting host."""
import json
import os
from pathlib import Path
import queue
import subprocess
import tempfile
import threading
import time
import tkinter as tk


def exercise(plugin, config, streams, samples, starts, incomplete, log):
    manifest = json.loads((plugin / "plugin.json").read_bytes())
    node = {k: config["connections"][0][k] for k in ("host", "port", "username")}
    node.update(label="Loopback", id="node", connectionId="conn", parentId=None,
                connectionState="active", terminalIds=["one"])
    window = tk.Tk()
    window.title(node["label"])
    window.geometry("600x360+60+80")
    window.update()
    import legacy_protocol

    try:
        legacy_protocol.exercise(plugin / manifest["runtime"]["entry"], manifest, node,
                                 log, window.update, (streams, samples, starts))
    except Exception:
        window.destroy()
        raise
    samples.clear()
    starts.clear()
    local = tempfile.TemporaryDirectory()
    profile = Path(local.name) / "plugin-config.json"
    storage = {"hosts": {}, "autoDirect": True}
    profile.write_text(json.dumps(storage))
    mode = "error"

    def launch():
        proc = subprocess.Popen([plugin / manifest["runtime"]["entry"]], stdin=subprocess.PIPE,
                                stdout=subprocess.PIPE, text=True, encoding="utf-8",
                                env=dict(os.environ, LOCALAPPDATA=local.name))
        inbox = queue.Queue()

        def consume():
            for line in proc.stdout:
                inbox.put(json.loads(line)["payload"])

        threading.Thread(target=consume, daemon=True).start()
        return proc, inbox

    child, packets = launch()

    def send(i, **fields):
        child.stdin.write(json.dumps(dict(protocolVersion=1, requestId=i,
                                          payload=dict(requestId=i, **fields))) + "\n")
        child.stdin.flush()

    def reply(i, value):
        send(i, result=dict(status="ok", value=value))

    def click(i, control, value, kind="click"):
        payload = dict(surfaceKind="tab", surfaceId="glass-settings", controlId=control,
                       type=kind, value=value)
        send(i, kind=dict(type="sendEvent", event=dict(name="ui.event", payload=payload)))

    schema = ""
    held = []
    controls = {}
    answer = True

    def index(rows):
        for row in rows:
            if "id" in row:
                controls[row["id"]] = row
            index(row.get("children", []))

    def restart():
        nonlocal child, packets, storage, schema
        child.stdin.close()
        child.wait(timeout=5)
        storage = json.loads(profile.read_bytes())
        schema = ""
        controls.clear()
        child, packets = launch()
        send("activate", kind=dict(type="activate", manifest=manifest, permissions=manifest["permissions"]))

    def save_poll(seconds):
        value = str(seconds)
        click(f"poll-{value}", "pollSeconds", value, "change")
        wait(lambda: controls.get("pollSeconds", {}).get("value") == value, "change interval")
        click(f"save-{value}", "save", controls["save"]["value"])
        wait(lambda: storage["hosts"].get("Loopback", {}).get("pollSeconds") == seconds
             and not controls["save"]["loading"] and "Applied in OxideTerm" in schema, "apply interval")

    def wait(condition, label, timeout=15):
        nonlocal schema, storage
        deadline = time.monotonic() + timeout
        while not condition():
            window.update()
            assert child.poll() is None, label
            if time.monotonic() >= deadline:
                raise AssertionError(f"{label}: {len(samples)} samples, {len(streams)} SSH streams, "
                                     f"{len(held)} delayed snapshots")
            try:
                call = packets.get(timeout=.05)
            except queue.Empty:
                continue
            reg = call.get("registration", {})
            if reg.get("kind") == "tab":
                schema = json.dumps(reg["metadata"]["schema"])
                controls.clear()
                index(reg["metadata"]["schema"]["sections"][0]["controls"])
            if call.get("type") != "callHostApi":
                continue
            request = call["requestId"]
            method = call["method"]
            if method == "getTree":
                if answer:
                    reply(request, [node])
                else:
                    held.append(request)
            elif method == "set":
                if mode == "error":
                    assert call["args"]["value"]["stopped"]["Loopback"]
                    send(request, result=dict(status="error"))
                    continue
                # Stock 2.6.0 changes memory before writing to disk. The
                # one-way set has no reply, and get sees the cached value.
                storage = call["args"]["value"]
                try:
                    profile.write_text(json.dumps(storage))
                except PermissionError:
                    assert mode == "readonly"
                else:
                    assert mode == "writeable"
            else:
                reply(request, {"getVersion": "2.6.0", "getTokens": {}, "get": storage}[method])

    try:
        send("activate", kind=dict(type="activate", manifest=manifest, permissions=manifest["permissions"]))
        wait(lambda: len(samples) >= 3 and "Live" in schema, "first live stream")
        answer = False
        wait(lambda: len(held) == 2, "delay an empty session snapshot")
        reply(held[0], [])
        wait(lambda: not streams and "Connect a Linux SSH host" in schema, "delayed close", 3)
        log("Delayed empty snapshot closed the live SSH stream before expiry.")
        answer = True
        wait(lambda: bool(streams) and "Live" in schema, "recover live stream")
        # An obsolete disconnect must not remove a newer working stream.
        reply(held[1], [])
        count = len(starts)
        before = len(samples)
        wait(lambda: len(samples) > before, "ignore stale empty snapshot")
        assert count == len(starts)
        answer = False
        wait(lambda: not streams and "Connect a Linux SSH host" in schema, "snapshot expired", 12)
        log("Out-of-order reply ignored. Silence expired the active session and disconnected SSH.")
        incomplete.set()
        answer = True
        wait(lambda: "No usable Linux counters" in schema and not streams, "counter rejection")
        incomplete.clear()
        click("retry-ssh", "retry", "Loopback")
        wait(lambda: bool(streams) and "Live" in schema, "manual recovery")
        log("Invalid counters paused monitoring. Retry restored live data.")
        answer = False
        started = time.monotonic()
        click("stop-test", "stopAuto", "Loopback")
        wait(lambda: not streams and "Stopped locally" in schema, "immediate Stop", 3)
        latency = time.monotonic() - started
        count = len(starts)
        answer = True
        end = time.monotonic() + 6
        wait(lambda: time.monotonic() >= end, "continued session updates", 8)
        assert len(starts) == count and not streams
        log(f"Stop closed loopback SSH in {latency:.3f}s despite failed storage. No reconnect in 6s.")
        mode = "readonly"
        profile.chmod(0o400)
        click("retry-write", "retrySave", "")
        wait(lambda: "memory only" in schema, "in-memory readback")
        assert storage["stopped"]["Loopback"] and "stopped" not in json.loads(profile.read_bytes())
        assert "preferences saved" not in schema
        profile.chmod(0o600)
        mode = "writeable"
        restart()
        wait(lambda: "Stop history" in schema and "Approval needed" in schema, "reject stale grant")
        assert not controls["autoDirect"]["value"]
        end = time.monotonic() + 6
        wait(lambda: time.monotonic() >= end, "prevent restart login", 8)
        assert len(starts) == count and not streams
        log("Read-only Windows file returned a cached Stop. After EXE restart stale grants made zero SSH logins.")

        save_poll(60)
        wait(lambda: len(starts) == count + 1 and "Live" in schema, "explicit approval")
        before = len(samples)
        wait(lambda: time.monotonic() - samples[-1][0] >= 18, "age the 60 s reading", 26)
        save_poll(3)
        wait(lambda: len(samples) >= before + 2, "two fresh readings", 12)
        assert len(starts) == count + 1 and len(streams) == 1
        log("60 s to 3 s with an 18 s old sample retained the same loopback SSH stream.")
        click("stop-saved", "remove-0", "Loopback")
        wait(lambda: not streams and "memory only" in schema, "stop persisted host")
        restart()
        wait(lambda: '"label": "Stopped"' in schema, "reload writable stop")
        assert "Stop history" not in schema and len(starts) == count + 1
        log("Writable Stop survived a second EXE restart without a new SSH login.")
    finally:
        profile.chmod(0o600)
        child.stdin.close()
        child.wait(timeout=5)
        window.destroy()
        local.cleanup()
