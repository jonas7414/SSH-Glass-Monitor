# OxideTerm 2.6.0 for Windows x64

[Windows test run](https://github.com/jonas7414/SSH-Glass-Monitor/actions/runs/52924536498) · [Released ZIP](https://github.com/jonas7414/SSH-Glass-Monitor/releases/tag/v0.2.20)

Two clean Windows Server 2022 runners used the official x64 installer and the same SSH Glass Monitor 0.2.20 ZIP. The workflow verifies both SHA-256 digests. The installed executable had digest `72221E8997F8E494C49CF064021347FF2542F6D82EC1378D4991DD23AE88C7DC`.

## Direct ZIP import failed

The native file picker accepted the ZIP and the preview showed the correct version. After clicking Install, the manager still showed zero installed plugins after 30 seconds. Neither the directory nor a registration appeared after restarting. The workflow reports this finding as a warning. Its green check only indicates that the test finished.

[ZIP preview](preview.png) · [Stalled installation](install.png) · [First restart check](https://github.com/jonas7414/SSH-Glass-Monitor/actions/runs/52924032521/job/163850726935)

## Installation from the plugins directory worked

The second runner extracted the verified ZIP into `%APPDATA%\OxideTerm\plugins\io.github.oxide-hud\` and clicked the power button in Plugin Manager. The plugin [became active](enabled.png). Opening the saved SSH session brought up the overlay automatically.

![Installed OxideTerm with the SSH Glass overlay](window.webp)

| Sample 5 | Sample 17, 36.09 seconds later |
| --- | --- |
| ![First card](first.png) | ![Updated card](later.png) |

The released plugin connected to a loopback SSH server on the runner. The server accepted the sampling command and supplied live Windows counters in the expected format. This test covers the installed client, SSH transport and rendering. It does not exercise a Linux shell. The test checked the overlay process, parent, window bounds, readings and chart pixels. At 1024 × 768 the right edge overlaps part of the toolbar.

## 繁體中文

兩台乾淨的 Windows 執行器分別測試同一份 ZIP。直接匯入能預覽，按下 Install 後卡在安裝中，重啟也沒有安裝紀錄。另一台將 ZIP 解壓到外掛目錄並在管理員啟用後，開啟 SSH 終端即可看到卡片。共收到 17 次取樣，兩張卡片相隔 36.09 秒。測試站用本機 SSH 傳送即時 Windows 計數器，未測試遠端 Linux 的取值指令。
