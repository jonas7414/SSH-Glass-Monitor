"""Run the packaged Windows EXE against real loopback SSH and a fault-injecting host."""
import json
import queue
import subprocess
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
    child = subprocess.Popen([plugin / manifest["runtime"]["entry"]], stdin=subprocess.PIPE,
                             stdout=subprocess.PIPE, text=True, encoding="utf-8")
    packets = queue.Queue()

    def consume():
        for line in child.stdout:
            packets.put(json.loads(line)["payload"])

    threading.Thread(target=consume, daemon=True).start()

    def send(i, **fields):
        child.stdin.write(json.dumps(dict(protocolVersion=1, requestId=i,
                                          payload=dict(requestId=i, **fields))) + "\n")
        child.stdin.flush()

    def reply(i, value):
        send(i, result=dict(status="ok", value=value))

    def click(i, control, value):
        payload = dict(surfaceKind="tab", surfaceId="glass-settings", controlId=control,
                       type="click", value=value)
        send(i, kind=dict(type="sendEvent", event=dict(name="ui.event", payload=payload)))

    schema = ""
    held = []
    storage = {"hosts": {}, "autoDirect": True}
    answer = True

    def wait(condition, label, timeout=15):
        nonlocal schema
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
                assert call["args"]["value"]["stopped"]["Loopback"]
                send(request, result=dict(status="error"))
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
    finally:
        child.stdin.close()
        child.wait(timeout=5)
        window.destroy()
