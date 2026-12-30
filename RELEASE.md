**SSH Glass Monitor 0.2.7** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.7/README.zh-TW.md)

![GitHub Dark](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.7/overlay/evidence/panel-dark.png) ![Code Light](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.7/overlay/evidence/panel-light.png)

- The overlay and disk menu follow OxideTerm’s application theme. Choose **Follow system** in OxideTerm to match Windows appearance.
- Disk usage appears as a horizontal bar followed by the exact percentage. The bar switches from the theme’s success color to warning at 70% and error at 90%.
- Shorter paths, aligned values and a subtle outline keep the panel compact. The chart target remains 30 FPS and SSH still samples every three seconds.

To upgrade, disable the plugin and extract the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**. Refresh and enable the plugin. Beta.2 ZIP import can stall.

Theme changes were tested in stock Linux beta.2. Screenshots show the Windows plugin in a Win32 test host under Wine with simulated readings over SSH. Native Windows end-to-end verification is pending.
