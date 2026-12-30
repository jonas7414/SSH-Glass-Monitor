**SSH Glass Monitor 0.2.8** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.8/README.zh-TW.md)

![Disk capacity on hover](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.8/overlay/evidence/disk-hover.png)

- Returning to an SSH tab restores its monitor without mouse movement. The plugin also checks for hidden overlay windows and repaints when the terminal regains focus.
- Existing monitors continue sampling every three seconds while the SSH session is active, even in a background tab. Only visible tabs start or retry a connection. Disconnecting or stopping monitoring ends sampling.
- Hover over a disk bar on the overlay or in the disk menu to see the full mount path and used, available and total space. The tooltip follows the theme, passes clicks through and uses the existing disk sample.

To upgrade, disable the plugin and extract the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**. Refresh and enable the plugin. Beta.2 ZIP import can stall.

Tested with two Win32 windows under Wine and simulated readings over SSH. Native Windows end-to-end verification with OxideTerm is pending.
