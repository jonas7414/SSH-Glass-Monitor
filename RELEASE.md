**SSH Glass Monitor v0.2.22** · Windows x64 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.22/README.zh-TW.md)

## Safer automatic monitoring

- A visible SSH terminal can start a separate login. Switching tabs keeps sampling active. Use **Stop** for one host or disable the plugin to stop all monitors.
- **Route blocked** pauses new logins for jump sessions, proxy rules and ambiguous SSH configurations, including Include and Match. The same checks apply to built-in SSH, Windows OpenSSH fallback and **Load disks**. Neither client inherits private routing settings from OxideTerm. Enable monitoring only where direct SSH is allowed.
- The permission set is unchanged. The [privacy and permissions guide](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.22/README.md#before-enabling-automatic-monitoring) explains local key use, background traffic, optional login and process details, and saved preferences.
- Both archives include third-party licenses. The source archive preserves Unix line endings in the remote sampler.

## Install or upgrade

The minimum host is now **OxideTerm 2.0.13**. On Windows 2.0.10, disabling a plugin could leave its SSH connection running. Upgrade the host before installing. Older hosts may need a tab switch to refresh session information. Disable the plugin before uninstalling.

**Moving from `io.github.oxide-hud`** (including the earlier v0.2.22 draft) — Disable the old plugin before enabling the new one. Keep the old plugin installed until you have verified the move. OxideTerm treats `io.github.ssh-glass-monitor` as a separate plugin with new permission approval. Without migration, defaults apply and previously stopped hosts can start monitoring again.

To keep preferences, **before enabling the new ID**, exit OxideTerm including the tray and back up `%APPDATA%\OxideTerm\plugin-config.json`. Download the [offline settings tool](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.22/migration/SSH-Glass-Migrate.html) with **Download raw file**, open it locally in Edge or Chrome and select the original file. Replace it with the downloaded copy named `plugin-config.json` while OxideTerm is still closed. Only the old `glassProfiles` preferences are copied to the new ID, including stopped hosts, key paths and card layouts. The tool leaves existing new-ID data untouched. Keep both files private. After checking the new settings, remove the disabled old plugin. To undo the move, close OxideTerm and restore the backup.

Verify the Windows ZIP against its SHA-256 file. Open **Plugin Manager → Installed → Open Directory** and extract the Windows ZIP into `io.github.ssh-glass-monitor`. Check that `plugin.json` is directly inside that folder. Refresh, review permissions and enable the new plugin. The stock 2.6.0 local ZIP importer can stall after preview. Use the folder method if this happens.

The plugin runs as the current Windows user. It requires a trusted host key and non-interactive key or agent access to a Linux host. No changes to OxideTerm are required.

## Marketplace compatibility

Marketplace v1 is frozen. Its original catalog and packages remain available. New listings and updates require a client that supports the v2 catalog. The catalog entry attached here is for review and does not indicate marketplace acceptance.
