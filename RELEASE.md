**SSH Glass Monitor 0.2.20** for Windows x64 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.20/README.zh-TW.md)

## Stable and older versions of OxideTerm

Use the same Windows ZIP on stable OxideTerm 2.6.0, earlier releases down to 2.0.10 and the 2.7 betas. No changes to OxideTerm are required.

- The settings page adapts to the available controls. Versions before 2.2.1 use one column. Versions before 2.3.3 use simpler labels.
- On 2.0.10 through 2.2.4, the monitor listens for connection and tab changes. You can start an SSH session without opening settings. After saving settings, switch back to the terminal to confirm the change.
- The same built-in SSH preference, automatic Windows OpenSSH fallback, per-host settings and 30 FPS chart target apply across versions.

OxideTerm 2.0.9 and earlier lack required permissions and form controls. The manifest excludes 2.8 and later until their plugin interfaces have been checked.

## Verification

Stock OxideTerm 2.0.10, 2.3.2 and 2.6.0 on Linux loaded the settings page and started monitoring a local SSH server. A test bridge forwarded protocol messages to the Windows plugin under Wine and reproduced the terminal window title. The 2.0.10 test also verified reconnection and saving the uptime option. These checks cover the plugin protocol and sampling. The Windows benchmark uses simulated host messages and real loopback SSH connections.

## Upgrade

Disable the plugin, extract the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**, refresh and enable it. Saved settings carry over. Use the folder method if ZIP import stalls on 2.7.0-beta.2.
