# SSH Glass Monitor 0.1.0

**English** · [繁體中文](README.zh-TW.md)

This Windows x64 preview monitors remote Linux hosts in OxideTerm 2.7.0-beta.2. It leaves your OxideTerm installation unchanged.

## Installation

1. Install Windows OpenSSH Client. Verify the server fingerprint before adding the key to `known_hosts`. You need direct access with a key or SSH agent. OpenSSH has its own host keys and authentication settings, separate from OxideTerm.
2. Extract the package to `%APPDATA%\OxideTerm\plugins\io.github.oxide-hud\`. Check that `plugin.json` is directly inside that folder. Back up `hud.json` before upgrading.
3. Open PowerShell in the plugin folder and run `.\Configure.ps1` once per SSH profile. Enter the exact profile name, endpoint, username and port. You can also specify a key file, mount point and opacity. Never enter a password. The script writes only to `hud.json`. If scripts are restricted, edit the UTF-8 file directly.
4. In **Plugin Manager → Installed**, select **Refresh** and enable **SSH Glass Monitor**. Review the native process and the `sessions.read` permission. Open a matching tab and allow 4–8 seconds for the first reading. You can close the Monitor sidebar.
5. To change disks, run the script again or edit `mount`. The plugin reads settings every two seconds. To uninstall, disable the plugin and remove its folder.

## Configuration example

```json
{
  "opacity": 65,
  "hosts": {
    "web-01": {
      "host": "192.0.2.10",
      "port": 22,
      "username": "dev",
      "identityFile": "C:/Users/USER/.ssh/id_ed25519",
      "mount": "/data"
    }
  }
}
```

Set background opacity from 10 to 100. Omit `identityFile` to use an agent or default keys. Use `knownHostsFile` to specify a verified host key list. An empty `hosts` object opens no connections.

If the overlay is missing, check that the tab title matches one unique profile and that the endpoint matches exactly. Test your connection with the command below, replacing the example values. Omit `-i` and its path when using an agent.

```powershell
ssh.exe -F none -T -o BatchMode=yes -o StrictHostKeyChecking=yes -p 22 -i C:/Users/USER/.ssh/id_ed25519 dev@192.0.2.10 "uname -s"
```

## Behavior and limits

- The plugin starts a separate Windows OpenSSH connection for each visible, configured session. A fixed script reads `/proc` and `df` every 3 seconds. The extra login may appear in server logs. The plugin does not read stored OxideTerm passwords or type into the terminal. It ignores local SSH configuration files. ProxyJump, interactive passwords and interactive MFA are unsupported.
- OxideTerm does not expose a direct mapping from tabs to native window handles. The plugin matches the parent process, unique title, node label and configured endpoint. Duplicate names, multiple terminals on one node, split panes, privacy masking or renamed tabs can hide the overlay. Avoid naming unrelated tabs after SSH profiles.
- The 282 × 150 pixel overlay keeps 60 seconds of history per node, connection and terminal ID. Stale readings disappear. Disk usage covers the root filesystem and mounts backed by devices under `/dev`. Network rates sum all interfaces except `lo`, so virtual interfaces can double-count traffic.
- The beta.2 `hostTools.runExtension` API timed out twice in Linux tests. This version uses system OpenSSH and does not request `host_tools.custom.execute`. Review native plugins carefully because they run with your local user permissions.

## Test coverage

- [Detached tabs](evidence/detached-live.png) on official Linux beta.2 used the Rust sampler with an X11 test renderer and two local SSH endpoints. Both sessions kept updating independently.
- [Win32 test windows](evidence/two.png) under Wine 10 used Windows OpenSSH and session metadata captured from Linux beta.2. Both connections reached the same Linux test machine. The test service added synthetic `/data` and `/backup pool` rows for [disk selection](evidence/disk.png).
- [Movement and resizing](evidence/moved.png) preserved the bottom-right offsets. Clicks reached the underlying windows. Duplicate titles hid both overlays and minimizing one window hid its overlay.
- The Windows build of OxideTerm could not initialize GPUI fonts under Wine. Native Windows integration, high DPI and multiple monitors still need testing.

## Build

Run `cargo test --locked` and `cargo build --release --locked` on Windows x64. Copy `target/release/oxide-hud.exe` to `bin/`. The Win32 fixture in `examples/windows_fixture.rs` expects a working directory containing `bin/` and test protocol frames on standard input and output.
