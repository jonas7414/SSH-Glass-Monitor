**SSH Glass Monitor 0.2.9** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.9/README.zh-TW.md)

Choose a different SSH polling interval for each host. In **SSH Glass Settings → Connection**, select the host, choose **SSH poll interval** and click **Save & monitor**.

![SSH poll interval options](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.9/overlay/evidence/settings-poll.png)

- Choose 1, 2, 3, 5, 10, 15, 30 or 60 seconds. Existing profiles default to 3 seconds.
- Changing the interval keeps the monitoring connection open and preserves the chart history. The local chart target remains 30 FPS.
- Startup uses two readings about one second apart to calculate rates. The monitor then uses the saved interval, even in a background tab.

To upgrade, disable the plugin and extract the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**. Refresh and enable the plugin. Beta.2 ZIP import can stall.

The settings screenshot uses stock Linux beta.2 with test profiles. The Windows overlay was tested under Wine with two local SSH connections. Native Windows end-to-end verification with OxideTerm is pending.
