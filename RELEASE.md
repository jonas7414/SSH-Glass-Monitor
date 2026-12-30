**SSH Glass Monitor 0.2.11** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.11/README.zh-TW.md)

Open two terminals on the same SSH node and choose **Split & window → Move to New Window**. Both windows now show a monitor. Drag the six-dot handle to move each card independently.

- The windows share one monitoring SSH connection, readings, poll interval and disk selection.
- Detaching a tab immediately shows the existing history. **Return to Main Window** keeps the original chart running.
- Separate SSH nodes keep separate histories. Use unique profile names. If OxideTerm reports fewer terminals than visible panes, the plugin hides ambiguous cards.

![One host and two independently positioned cards in Win32 test windows under Wine](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.11/overlay/evidence/same-server-drag.png)

**Upgrade** by disabling the plugin and extracting the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**. Refresh and enable the plugin. Existing settings carry over. Beta.2 ZIP import can stall.

We tested [detached tabs in stock Linux beta.2](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.11/overlay/evidence/same-server-linux.png) with a bridge forwarding live session data to the Windows plugin under Wine. During a 1-second polling test, the intervals across detaching and docking were 0.982 s and 0.990 s. Native Windows end-to-end verification with OxideTerm is pending.
