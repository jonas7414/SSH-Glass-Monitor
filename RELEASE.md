**SSH Glass Monitor 0.2.5** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.5/README.zh-TW.md)

- Charts now target **30 FPS** across visible overlays, including while the disk menu is open. SSH still samples **every 3 seconds**. The displayed numbers come directly from those readings.
- The plugin uses a shared frame timer, skips missed frames and updates only the chart area during scrolling. Window changes trigger position checks. Animation pauses when all overlays are hidden.
- No new plugin permissions or changes to saved profiles are required.

To upgrade, disable the plugin and extract the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**. Refresh and enable the plugin. Beta.2 ZIP import can stall.

Tested with two Win32 windows and two SSH connections under Wine. Native Windows end-to-end verification is pending.
