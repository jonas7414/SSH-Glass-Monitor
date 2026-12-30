**SSH Glass Monitor 0.2.15** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.15/README.zh-TW.md)

**Connect and monitor automatically.** Open a uniquely named Linux SSH terminal and keep it visible. The card appears after a few seconds. You can stay in the terminal on first use.

- New hosts start with 3-second sampling, a one-minute chart, the root disk `/` and the five optional features off. Global opacity starts at 65%. Your saved profiles and opacity carry over.
- SSH Glass uses a separate Windows OpenSSH connection. It requires a verified host key and non-interactive key or agent access. After an unsuccessful first automatic login, fix OpenSSH access and reconnect or click **Save & monitor**.
- **Stop** under **Overlay** or **Saved hosts** removes the monitoring profile and remembers the stopped name across reconnects. **Save & monitor** resumes monitoring. Earlier versions did not record stops, so previously removed profiles will start with defaults.
- Automatic monitoring creates no saved profile until you change the disk on the card or explicitly save settings.

![Default settings and the Stop button in stock OxideTerm Linux beta.2](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.15/overlay/evidence/settings-auto.png)

**Upgrade** by disabling the plugin, extracting the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**, refreshing and enabling the plugin. Beta.2 ZIP import can stall.

Tests used stock Linux beta.2 with a bridge to the Windows plugin under Wine and local SSH endpoints. Native Windows end-to-end testing with OxideTerm remains pending.
