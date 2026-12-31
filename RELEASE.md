**SSH Glass Monitor v0.2.22** · Windows x64 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.22/README.zh-TW.md)

## Safer automatic monitoring

- A visible SSH terminal can start a separate login. Switching tabs keeps sampling active. Use **Stop** for one host or disable the plugin to stop all monitors.
- **Route blocked** pauses new logins for jump sessions, proxy rules and ambiguous SSH configurations, including Include and Match. The same checks apply to built-in SSH, Windows OpenSSH fallback and **Load disks**. Neither client inherits private routing settings from OxideTerm. Enable monitoring only where direct SSH is allowed.
- The permission set is unchanged. The [privacy and permissions guide](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.22/README.md#before-enabling-automatic-monitoring) explains local key use, background traffic, optional login and process details, and saved preferences.
- Both archives include third-party licenses. The source archive preserves Unix line endings in the remote sampler.

## Install or upgrade

The minimum host is now **OxideTerm 2.0.13**. On Windows 2.0.10, disabling a plugin could leave its SSH connection running. Upgrade the host before installing. Older hosts may need a tab switch to refresh session information. Disable the plugin before uninstalling.

Verify the Windows ZIP against its SHA-256 file. Disable any previous version, open **Plugin Manager → Installed → Open Directory** and extract the Windows ZIP into `io.github.oxide-hud`. Check that `plugin.json` is directly inside that folder. Refresh and enable SSH Glass Monitor. Existing preferences carry over. The stock 2.6.0 local ZIP importer can stall after preview. Use the folder method if this happens.

The plugin runs as the current Windows user. It requires a trusted host key and non-interactive key or agent access to a Linux host. No changes to OxideTerm are required.

## Marketplace compatibility

Marketplace v1 is frozen. Its original catalog and packages remain available. New listings and updates require a client that supports the v2 catalog. The catalog entry attached here is for review and does not indicate marketplace acceptance.
