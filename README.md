# SSH Glass Monitor for OxideTerm

**English** · [繁體中文](README.zh-TW.md)

Watch CPU, memory, network traffic and disk usage on a remote Linux host from the bottom-right corner of your SSH window. The translucent overlay follows the window and lets mouse clicks pass through to the terminal. It works without changes to OxideTerm.

[Download the 0.1.0 preview](https://github.com/jonas7414/oxideterm-server-status-bar/releases/tag/v0.1.0) · [Configuration and testing](overlay/README.md) · [MIT license](LICENSE)

![Two independent overlays on Win32 test windows](overlay/evidence/two.png)

The screenshot shows Win32 test windows under Wine. We tested detached tabs separately on the official Linux beta with a test renderer. End-to-end testing on native Windows is still pending.

## Getting started

You need Windows x64, OxideTerm 2.7.0-beta.2, Windows OpenSSH Client and a Linux host that accepts non-interactive SSH key authentication. Verify the host fingerprint with Windows OpenSSH first.

1. Download `SSH-Glass-0.1.0-Windows-x64.zip` and its `.sha256` file from [Releases](https://github.com/jonas7414/oxideterm-server-status-bar/releases). Verify the checksum.
2. Extract the ZIP to `%APPDATA%\OxideTerm\plugins\io.github.oxide-hud\`. Check that this folder contains `plugin.json`.
3. Run `.\Configure.ps1` in PowerShell from the plugin folder, or use the [hud.json example](overlay/README.md#configuration-example). Set the profile name, host, user, port, mount point and opacity.
4. In **Plugin Manager → Installed**, select **Refresh**, enable **SSH Glass Monitor** and open the matching SSH tab.

Each visible, configured session opens a separate OpenSSH connection. The overlay samples every 3 seconds and shows the last 60 seconds of activity. You can close the Monitor sidebar. Give each SSH profile a unique name and keep its tab title identical. The overlay hides when it cannot identify a window.

## Permissions and connections

The plugin uses `sessions.read` to match nodes and terminal IDs. Its local Rust process starts Windows OpenSSH to run a [fixed sampling script](overlay/src/sample.sh). It does not read passwords saved in OxideTerm. Enable monitoring only on hosts where extra SSH connections are permitted. Disable the plugin to stop sampling.

## Build and test

Install stable Rust and Python 3.11 or later on Windows x64. From the repository root, run the following commands.

```powershell
cd overlay
cargo test --locked
cargo build --release --locked
python package.py
```

Find the packages in `dist/`. See the [GitHub Actions workflow](.github/workflows/release.yml) for release automation.
