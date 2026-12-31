**SSH Glass Monitor 0.2.17** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.17/README.zh-TW.md)

**Lower overhead for multiple SSH sessions**

- Windows on the same SSH node and connection share the rendered card, chart cache and existing sampler. Each window keeps its own position, drag handle, disk arrow and click-through behavior.
- The plugin releases the bitmap when the last card for that connection disappears. Background polling and up to 20 minutes of history continue. Different node or connection IDs keep separate readings and OpenSSH processes.
- Each worker reuses short response buffers and parses counters, mounts and optional details before taking the lock shared with the animation thread. The default SSH poll interval remains 3 seconds. Visible charts still target 30 FPS.
- History grows in smaller blocks and releases spare capacity as fast samples age out. Historical graph values use 32-bit floats. The newest reading, counter calculations and timestamps retain their previous precision.

**Measurements compared with 0.2.16**

| Work measured | Before | After |
| --- | ---: | ---: |
| Draw charts for 8 independent sessions, offscreen | 574 µs/frame | 299 µs/frame |
| Parse one sample with two disks and update its history | 1.70 µs | 0.84 µs |
| History buffer per session at 3-second polling | 28 KiB | 16.25 KiB |
| History buffer per session at 1-second polling | 112 KiB | 47.5 KiB |

These are component measurements on a Linux test machine. Times are medians of three alternating release-build runs. The chart test used 21 readings per session and 1,800 frames at simulated 30 Hz timestamps. Memory figures cover the allocated history ring after an hour of simulated polling. The tests exclude SSH transport, window presentation and other process memory.

Win32 tests under Wine used eight windows and local SSH test endpoints. Eight windows on the same connection used one monitoring login. Eight distinct connections used eight logins. The desktop, SSH clients and graphics drivers affect total CPU usage and frame rate. Native Windows end-to-end testing with OxideTerm remains pending.

**Upgrade** by disabling the plugin, extracting the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**, refreshing and enabling the plugin. Saved settings carry over. Beta.2 ZIP import can stall.
