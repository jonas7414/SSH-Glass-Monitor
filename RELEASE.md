**SSH Glass Monitor 0.2.4** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.4/README.zh-TW.md)

- The disk menu now matches the overlay’s dark translucent background and opacity. Usage and charts update across windows while the menu stays open.
- Scroll or use the arrow keys to browse. Press Enter to select or Esc to dismiss. A change in the set of mounts closes the list to prevent accidental selection.
- Anti-aliased charts scroll locally between SSH readings. Numeric measurements still update every three seconds. No extra SSH commands are required.
- Disable the previous version, extract the Windows ZIP into the io.github.oxide-hud folder in **Plugin Manager → Open Directory**, refresh and enable. Beta.2 ZIP import can stall.

Recorded in a Win32 test host under Wine using SSH and simulated disk rows. Native Windows end-to-end verification is pending.

![Live disk selector](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.4/overlay/evidence/live-menu.gif)
