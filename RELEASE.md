**SSH Glass Monitor v0.2.22** · Windows x64 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.22/README.zh-TW.md)

## Safer automatic monitoring

- Direct logins are off until approved. In **SSH Glass → Settings**, verify the endpoint and choose **Allow direct SSH & save**. Only enable **Allow automatic direct SSH for all eligible hosts** if every host permits direct access. Migration does not grant these approvals.
- **Stop** disconnects the monitor immediately, even if saving fails. A local revision in `%LOCALAPPDATA%\io.github.ssh-glass-monitor\stop-revision` helps detect stale settings without storing host names or credentials. A mismatch on restart pauses all previous direct approvals. If both writes fail, disable the plugin before restarting. Correct storage permissions and choose **Retry save**. Delayed session replies are ordered, stale polling snapshots expire after eight seconds and incomplete counter streams pause with **Retry**.
- Stopping a host removes its individual approval. Old Save buttons cannot grant new consent, and stopping another host preserves pending edits.
- Shortening a poll interval keeps a live SSH stream. A delayed reader still sees the final pause after three invalid replies.
- The offline tool validates endpoints, disks, layouts and the 256 KiB storage limit before copying. It handles nested storage and ships with a separate checksum.
- **Route blocked** pauses new logins for jump sessions, proxy rules and ambiguous SSH configurations, including Include and Match. The same checks apply to built-in SSH, Windows OpenSSH fallback and **Load disks**. Neither client inherits private routing settings from OxideTerm. Enable monitoring only where direct SSH is allowed.
- OxideTerm 2.0.13–2.2.4 receives one follow-up event when SSH Glass needs a fresh session list. The new `events.emit` permission sends only the plugin-scoped event name `recheck`. The shared package requires approval on every version. Hosts from 2.2.5 onward use polling and never send this event. On older hosts only new SSH connection transitions may incur the 200 ms wait. Pending rechecks are combined and settings edits no longer query the session tree. **Refresh sessions** is available in Settings. A missing reply or unconfirmed window disappearance pauses sampling after an eight-second grace period. The [privacy and permissions guide](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.22/README.md#before-enabling-automatic-monitoring) explains local key use, background traffic, optional login and process details, and saved preferences.
- Both archives include third-party licenses. The source archive preserves Unix line endings in the remote sampler.

## Install or upgrade

The minimum host is now **OxideTerm 2.0.13**. On Windows 2.0.10, disabling a plugin could leave its SSH connection running. Upgrade the host before installing. In Plugin Manager, disable SSH Glass and wait for `oxide-hud.exe` to exit before uninstalling. The HUD and its OpenSSH children now run with a working directory outside the package. Direct removal in 2.6.0 can still start deleting files while the process is running. Wait for those processes to exit and retry in Plugin Manager if necessary. Reinstalling the same ID requires fresh native approval but may reuse the saved direct SSH preferences after enabling.

The stable ID `io.github.ssh-glass-monitor` now matches the project name.

**Moving from `io.github.oxide-hud`** (including the earlier v0.2.22 draft) — Disable the old plugin before enabling the new one. Keep the old plugin installed until you have verified the move. OxideTerm treats `io.github.ssh-glass-monitor` as a separate plugin with new permission approval. Without migration the list of stopped hosts is lost. Enabling automatic direct access could restart those monitors.

To keep preferences, **before enabling the new ID**, exit OxideTerm including the tray and back up `%APPDATA%\OxideTerm\plugin-config.json`. Download the [v0.2.22 offline settings tool](https://github.com/jonas7414/SSH-Glass-Monitor/releases/download/v0.2.22/SSH-Glass-0.2.22-Migrate.html) and its [SHA-256 file](https://github.com/jonas7414/SSH-Glass-Monitor/releases/download/v0.2.22/SSH-Glass-0.2.22-Migrate.html.sha256). The [reviewed source](https://github.com/jonas7414/SSH-Glass-Monitor/blob/09e1d0c577a3884a6b440a951866a9b87d21f71c/migration/SSH-Glass-Migrate.html) has SHA-256 `f843eb41f0eb1d712794facad7825992d666e3af07ea85d5a763ce18433ba849`. Verify the file, open it locally in Edge or Chrome and select the original file. Replace it with the downloaded copy named `plugin-config.json` while OxideTerm is still closed. Only the old `glassProfiles` preferences are copied to the new ID, including stopped hosts, key paths and card layouts. The tool leaves existing new-ID data untouched. Keep both files private. After checking the new settings, remove the disabled old plugin. To undo the move, close OxideTerm and restore the backup.

Verify the Windows ZIP against its SHA-256 file. Open **Plugin Manager → Installed → Open Directory** and extract the Windows ZIP into `io.github.ssh-glass-monitor`. Check that `plugin.json` is directly inside that folder. Refresh, review permissions and enable the new plugin. The stock 2.6.0 local ZIP importer can stall after preview. Use the folder method if this happens.

The plugin runs as the current Windows user. It requires a trusted host key and non-interactive key or agent access to a Linux host. No changes to OxideTerm are required.

## Marketplace compatibility

Marketplace v1 is frozen. Its original catalog and packages remain available. New listings and updates require a client that supports the v2 catalog. The catalog entry attached here is for review and does not indicate marketplace acceptance.
