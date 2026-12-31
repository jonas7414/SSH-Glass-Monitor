"""Windows runner only. All SSH traffic and disposable keys stay on the runner."""
import asyncio
import json
import os
import subprocess
import tempfile
import time
import tkinter as tk
from collections import Counter
from pathlib import Path

import asyncssh

ROOT = Path(__file__).resolve().parents[1]
EXE = ROOT / "target/release/oxide-hud.exe"
MANIFEST = json.loads((ROOT / "plugin.json").read_text())
SCRIPT = (ROOT / "src/sample.sh").read_text().strip()
REPORT = ROOT / "measurements.json"


async def run_mode(directory, builtin, report):
    mode = "built-in" if builtin else "OpenSSH"
    listeners, tree, hosts = [], [], {}
    logins, polls = Counter(), Counter()
    rejected = 0
    identity = directory / "identity"
    known = directory / "known_hosts"
    ssh_dir = Path(os.environ["SystemRoot"]) / "System32/OpenSSH"
    # Exercise the runner's own key format and Windows file permissions.
    subprocess.run([str(ssh_dir / "ssh-keygen.exe"), "-q", "-t", "ed25519",
                    "-N", "", "-f", str(identity)], check=True)
    public = directory / "identity.pub"
    server_key = asyncssh.generate_private_key("ssh-ed25519")

    async def respond(process):
        nonlocal rejected
        # Simulate /proc responses only. Never execute a received command.
        if (process.command or "").replace("\r", "").strip() != SCRIPT:
            rejected += 1
            process.exit(1)
            return
        port = process.get_extra_info("sockname")[1]
        logins[port] += 1
        try:
            async for tick in process.stdin:
                if tick.strip():
                    break
                polls[port] += 1
                n = polls[port]
                process.stdout.write(
                    f"C {n*300} {n*180+n%2*30}\nM 10000 {4000+n%3*500}\n"
                    f"N {n*20000+n%2*4000} {n*5000+n%3*1000}\n"
                    f"T {n*3}\nD 54% 1000 540 460 /\nEND\n"
                )
        finally:
            process.exit(0)

    for i in range(8):
        server = await asyncssh.listen(
            "127.0.0.1", 0, server_host_keys=[server_key],
            authorized_client_keys=str(public), process_factory=respond,
        )
        listeners.append(server)
        port = server.get_port()
        name = f"node{i}"
        addr = dict(host="127.0.0.1", port=port, username="monitor")
        tree.append(dict(**addr, label=name, id=name, connectionId=name,
                         connectionState="active", terminalIds=[str(i)]))
        hosts[name] = dict(**addr, identityFile=identity.as_posix(),
                           knownHostsFile=known.as_posix(), builtInSsh=builtin)
        with known.open("ab") as f:
            f.write(f"[127.0.0.1]:{port} ".encode() + server_key.export_public_key())

    pipe = asyncio.subprocess.PIPE
    hud = await asyncio.create_subprocess_exec(
        str(EXE), cwd=directory, stdin=pipe, stdout=pipe, stderr=pipe)
    windows = []
    for node in tree:
        panel = tk.Toplevel(ROOT_WINDOW)
        panel.title(node["label"])
        i = len(windows)
        panel.geometry(f"380x265+{20+280*(i%4)}+{20+300*(i//4)}")
        windows.append(panel)

    def send(request_id, **fields):
        payload = dict(requestId=request_id, **fields)
        msg = dict(protocolVersion=1, requestId=request_id, payload=payload)
        hud.stdin.write((json.dumps(msg) + "\n").encode())

    async def protocol():
        send("start", kind=dict(type="activate", manifest=MANIFEST, permissions=MANIFEST["permissions"]))
        while line := await hud.stdout.readline():
            call = json.loads(line)["payload"]
            if call.get("type") == "callHostApi":
                result = {"getTree": tree, "getTokens": {},
                          "get": dict(opacity=65, hosts=hosts)}[call["method"]]
                send(call["requestId"], result=dict(status="ok", value=result))

    async def frame_counts():
        async for line in hud.stderr:
            if line.startswith(b"frames "):
                _, count, seconds, presented = line.split()
                intervals.append([int(count), float(seconds), int(presented)])
            elif len(errors) < 4:
                errors.append(line.decode(errors="replace").strip()[:200])

    async def pump():
        while True:
            ROOT_WINDOW.update()
            await asyncio.sleep(.02)

    intervals = []
    errors = []
    tasks = [asyncio.create_task(f()) for f in (pump, protocol, frame_counts)]
    try:
        deadline = time.monotonic() + 50
        while not intervals:
            for task in tasks:
                if task.done():
                    task.result()
                    raise RuntimeError("Test host stopped")
            if time.monotonic() > deadline:
                raise RuntimeError(f"Missing cards. Logins {len(logins)}, polls {sum(polls.values())}, "
                                   f"unexpected commands {rejected}. {' '.join(errors)}")
            await asyncio.sleep(.25)
        intervals.clear()
        previous = polls.copy()
        command = f"& './tools/Measure-SshGlass.ps1' -Seconds 20 -HudId {hud.pid} | ConvertTo-Json"
        reader = await asyncio.create_subprocess_exec(
            "pwsh", "-NoProfile", "-Command", command, cwd=ROOT, stdout=pipe, stderr=pipe)
        stdout, err = await reader.communicate()
        if reader.returncode:
            raise RuntimeError("Windows process measurement failed " + err.decode(errors="replace")[-350:])
        usage = json.loads(stdout)
        assert usage[1]["Count"] == (0 if builtin else 8), f"Unexpected process counts {usage}"
        assert len(logins) == 8 and all(n == 1 for n in logins.values()), "Session restarted"
        assert all(polls[p] - previous[p] >= 5 for p in logins), "Missing polls"
        assert len(intervals) >= 3, "Missing frame counts"
        elapsed = sum(s for _, s, _ in intervals)
        fps = sum(n for n, _, _ in intervals) / elapsed
        per_card = sum(n for _, _, n in intervals) / (8 * elapsed)
        report[mode] = dict(usage=usage, fps=fps, presentationsPerCard=per_card,
                            intervals=intervals, connections=len(logins))
        print(json.dumps(report[mode], indent=2))
        print(f"::notice title=Eight sessions with {mode}::{json.dumps(report[mode])}")
    finally:
        if hud.returncode is None:
            send("exit", kind=dict(type="deactivate"))
            try:
                await asyncio.wait_for(hud.wait(), 8)
            except TimeoutError:
                hud.kill()
                await hud.wait()
        for task in tasks:
            task.cancel()
        await asyncio.gather(*tasks, return_exceptions=True)
        for window in windows:
            window.destroy()
        for listener in listeners:
            listener.close()
            await listener.wait_closed()


async def main():
    report = {}
    for mode in (False, True):
        try:
            with tempfile.TemporaryDirectory(dir=os.getenv("RUNNER_TEMP")) as name:
                await run_mode(Path(name), mode, report)
        except Exception as exc:
            report[str(mode)] = dict(error=str(exc))
            print(type(exc).__name__, exc)
            message = " ".join(str(exc).splitlines()).replace("%", "%25")
            print(f"::error title=SSH test (built-in {mode})::{type(exc).__name__} {message}")
        REPORT.write_text(json.dumps(report, indent=2))
    if "OpenSSH" not in report or "built-in" not in report:
        raise RuntimeError("Missing Windows measurements")
    if "GITHUB_STEP_SUMMARY" in os.environ:
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
            print("## Eight independent SSH monitors\n\n```json", file=f)
            print(REPORT.read_text(), file=f)
            print("```", file=f)


if __name__ == "__main__":
    ROOT_WINDOW = tk.Tk()
    ROOT_WINDOW.withdraw()
    try:
        asyncio.run(main())
    finally:
        ROOT_WINDOW.destroy()
