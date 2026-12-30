**SSH Glass Monitor 0.2.12** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.12/README.zh-TW.md)

Open **SSH Glass → Settings** and select a host. Under **System details**, choose which readings to show.

- **Uptime and boot time** displays elapsed time and the server’s local boot time with its UTC offset.
- **Load average** shows the 1, 5 and 15 minute averages.
- **Logged-in users** counts distinct accounts reported by `who` and displays up to two names. The plugin runs `who` only when enabled. Hosts without login records can report zero.

The settings tab previews your changes with sample data. Click **Preview actual size** for a draggable Windows card, then **Save & monitor** to apply your choices to all windows for that host. The options start off and preserve chart history when changed.

![Actual-size preview with sample data under Wine](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.12/overlay/evidence/preview-details.png)
![Live readings over SSH in a Win32 test window under Wine](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.12/overlay/evidence/live-details.png)

**Upgrade** by disabling the plugin and extracting the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**. Refresh and enable the plugin. Existing settings carry over. Beta.2 ZIP import can stall.

We tested the [settings tab](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.12/overlay/evidence/settings-details.png) in stock Linux beta.2 through a bridge to the Windows plugin under Wine. Win32 test windows verified independent host settings, shared readings across detached windows and changes without reconnecting. Native Windows end-to-end verification with OxideTerm is pending.
