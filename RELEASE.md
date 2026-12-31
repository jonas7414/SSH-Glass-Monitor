**SSH Glass Monitor 0.2.16** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.16/README.zh-TW.md)

**See whether monitoring is live.** The status bar shows when a host is waiting for its terminal, starting, receiving data or stopped. If a new host shows **No data**, check Windows OpenSSH access and the verified host key, click **Retry** and return to the terminal.

- Select a disk directly from live readings. **Load disks** is available when you need a separate lookup.
- See the chart range next to each poll interval and an **Unsaved** badge while editing. **Stop** has moved to the status bar for automatic hosts. Saved profiles still have their own Stop buttons.
- Match CPU, RAM, RX and TX to their charts by color. The plugin adjusts low-contrast theme colors. Network totals exclude loopback even when large counters touch the interface name.
- The Linux sampler runs two external programs per default poll, down from six. Chart drawing reuses coverage masks between readings at the same 30 FPS target, adding about 17 KiB per chart panel. Unchanged session updates skip rebuilding the settings form.

![Live monitoring and disk selection in stock OxideTerm Linux beta.2](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.16/overlay/evidence/settings-auto.png)

**Performance measurements** on one Linux test machine, compared with 0.2.15

| Work measured | Before | After |
| --- | ---: | ---: |
| Draw four charts for one window | 103 µs/frame | 62 µs/frame |
| Draw four charts each for two windows | 213 µs/frame | 109 µs/frame |
| Default sampler script and child processes | 43.2 ms CPU/poll | 16.4 ms CPU/poll |

Chart times are medians of three alternating release-build runs of 3,500 frames with 21 samples, 3-second polling and simulated 30 Hz timestamps. The offscreen test excludes window presentation. Sampling times are medians of five alternating runs of 20 polls with optional details disabled. SSH transport and whole-app CPU usage were outside these measurements.

**Upgrade** by disabling the plugin, extracting the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**, refreshing and enabling the plugin. Saved settings carry over. Beta.2 ZIP import can stall.

UI checks used stock Linux beta.2 with a test bridge, Win32 test windows under Wine and local SSH endpoints. End-to-end testing with native Windows OxideTerm remains pending.
