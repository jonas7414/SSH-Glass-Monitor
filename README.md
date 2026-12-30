# SSH Glass Monitor for OxideTerm

**English** · [繁體中文](README.zh-TW.md)

Monitor Linux CPU, memory, network traffic and disk usage in a click-through overlay. Choose the SSH host, disk and opacity inside OxideTerm. No core changes, PowerShell scripts or JSON editing required.

[Download v0.2.0 for Windows x64](https://github.com/jonas7414/oxideterm-server-status-bar/releases/download/v0.2.0/SSH-Glass-0.2.0-Windows-x64.zip) · [Checksums](https://github.com/jonas7414/oxideterm-server-status-bar/releases/tag/v0.2.0) · [Details and testing](overlay/README.md)

![Settings in the official Linux beta.2 test environment](overlay/evidence/reopened.png)

## Install on OxideTerm 2.7.0-beta.2

1. Install Windows OpenSSH Client. You need direct, non-interactive key or agent access and a verified host key in OpenSSH’s known_hosts. OxideTerm’s stored passwords and trust decisions are separate.
2. Disable any previous version. In **Plugin Manager → Installed → Open Directory**, create `io.github.oxide-hud` and extract the Windows ZIP into it. Check that `plugin.json` sits directly in this folder. Use **Refresh** and enable **SSH Glass Monitor**. Review the native process permissions before enabling.
3. Connect to a Linux SSH profile with a unique name and one terminal. **SSH Glass Settings** opens on first activation. Reopen it from **SSH Glass** in the sidebar. This is a plugin tab. Beta.2 does not expose dynamic controls on the generic plugin details page.
4. Select **SSH host**. Optionally supply private key and known_hosts file paths. Click **Load disks**, select **Disk** and set **Overlay opacity** (10–100%, shared by all hosts). Click **Save and monitor**, then switch back to the terminal. Repeat for each host. Use **Stop monitoring** to remove a saved profile.

**Beta.2 import issue** — Import Package recognized the ZIP preview but stalled on Install in both Linux tests. Use the directory method above. Upgrading from 0.1.0 requires selecting your hosts again. The plugin ignores the old hud.json.

## How it works

The native Rust plugin requests `sessions.read`, `ui.write` and `plugin.settings.write` for session matching, controls and persistent plugin storage. Loading disks starts a short OpenSSH connection. Each configured visible session uses a separate SSH login for a fixed sampling script every three seconds. Keep the tab title identical to the profile name. The Monitor panel may stay closed.

![Win32 fixture under Wine with two independent disks](overlay/evidence/windows-020.png)

The screenshots show the official Linux beta with a test build and Win32 test windows under Wine. Native Windows end-to-end verification is pending.
