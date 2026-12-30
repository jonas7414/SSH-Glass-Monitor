**SSH Glass Monitor 0.2.6** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.6/README.zh-TW.md)

- **Load disks** and **Save & monitor** now sit side by side. Connection and overlay settings stack when the window gets narrow.
- Each saved host has a connection badge, a disk path and a small **Stop** button. Hover over a shortened name or path to see the full text.
- Existing profiles, permissions, 30 FPS chart timing and three-second SSH sampling are unchanged.

To upgrade, disable the plugin and extract the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**. Refresh and enable the plugin. Beta.2 ZIP import can stall.

![Settings on Linux beta.2 with a test build and simulated host data](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.6/overlay/evidence/settings.png)

Tested the settings page in stock OxideTerm Linux beta.2 with a Linux plugin build, simulated session data and a local SSH test endpoint. Native Windows UI verification is pending.
