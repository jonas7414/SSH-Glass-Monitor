**SSH Glass Monitor 0.2.13** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.13/README.zh-TW.md)

**Users** now shows just the number of distinct accounts. Hover over the row to see the full account name, source IPv4 or IPv6 address and server-local login time for each session. Clicks pass through to the terminal, just as they do on the disk meter.

![Two accounts with three sessions in a Win32 test window under Wine, using sample login records](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.13/overlay/evidence/users-hover.png)

- Turn on **SSH Glass → Settings → System details → Logged-in users** and click **Save & monitor**. Existing choices carry over.
- The tooltip shows three sessions per page and cycles every six seconds. Missing IPs and times appear as a dash.
- When enabled, the existing SSH sampler reads `who` and receives up to 128 session details per poll. The count includes all distinct accounts. The plugin keeps details in memory and hovering makes no additional request.

**Upgrade** by disabling the plugin, extracting the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**, refreshing and enabling the plugin. Beta.2 ZIP import can stall.

Tests used stock Linux beta.2 with a bridge to the Windows plugin under Wine, local SSH endpoints and GNU `who` with sample login records. Native Windows end-to-end testing with OxideTerm remains pending.
