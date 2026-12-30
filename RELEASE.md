**SSH Glass Monitor 0.2.10** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.10/README.zh-TW.md)

- **Split panes keep the monitor visible.** Splitting one SSH terminal vertically or horizontally shares the same overlay and monitoring connection. Closing either pane keeps the chart history. Use separate tabs or windows for different hosts.
- **Charts follow the SSH poll interval.** The header shows a range of 20 intervals. The default 3 seconds shows 1 minute. Polling every 60 seconds shows 20 minutes. No additional setting is required.
- Changing the interval rescales the readings already collected for that connection. New charts fill from the right. Animation still targets 30 FPS without extra SSH polling.

![One-minute chart](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.10/overlay/evidence/chart-1m.png) ![Twenty-minute chart after about eight minutes](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.10/overlay/evidence/chart-20m.png)

To upgrade, disable the plugin and extract the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**. Refresh and enable the plugin. Existing profiles and polling settings carry over. Beta.2 ZIP import can stall.

Tested with two local SSH connections and a Win32 host under Wine simulating OxideTerm’s split titles and terminal IDs. Full 20-minute chart coverage was tested with simulated timestamps. Native Windows end-to-end verification with OxideTerm is pending.
