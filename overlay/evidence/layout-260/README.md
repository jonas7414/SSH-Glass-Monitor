# SSH Glass Monitor on Windows · Windows 實測截圖

GitHub Actions installed the official Windows x64 build of OxideTerm 2.6.0 and enabled SSH Glass from its plugin directory. These lossless captures show the application window. Each SSH endpoint served live Windows CPU, memory, network and volume counters over loopback. Display scaling was 100%.

GitHub Actions 使用官方 OxideTerm 2.6.0 Windows x64 安裝版，從外掛目錄啟用 SSH Glass。以下是應用程式視窗的無損截圖。兩個測試端點都透過本機 SSH 回傳 Windows 執行器的即時數據，顯示縮放為 100%。

## Toolbar clearance · 右側工具列

[Display test · 解析度測試](https://github.com/jonas7414/SSH-Glass-Monitor/actions/runs/52926694210)

| Screen 螢幕 | Window 視窗 | Right gap 右側間距 |
| --- | --- | --- |
| [1024 × 768](default.webp) | 1024 × 720 | 56 px |
| [1024 × 768](compact.webp) | 840 × 608 | 56 px |
| [1280 × 720](1280.webp) | 1280 × 672 | 56 px |
| [1366 × 768](1366.webp) | 1366 × 720 | 56 px |
| [1600 × 900](1600.webp) | 1600 × 852 | 56 px |
| [1920 × 1080](1920.webp) | 1920 × 1032 | 56 px |

![Default placement · 預設位置](default.webp)

## Saved layouts · 每台伺服器分別記憶

[Persistence and reset test · 儲存與重設測試](https://github.com/jonas7414/SSH-Glass-Monitor/actions/runs/52926917023)

| SSH port 連接埠 | Action 操作 | Position 座標 | Size 尺寸 |
| --- | --- | --- | --- |
| 22983 | [Drag and enlarge 拖曳放大](resized.webp) | 460, 247 | 370 × 197 |
| 22983 | [Restart 重啟](restored.webp) | 460, 247 | 370 × 197 |
| 22984 | [First connection 首次連線](other.webp) | 678, 76 | 282 × 150 |
| 22984 | [Shrink and reopen 縮小後重啟](second.webp) | 730, 168 | 230 × 122 |
| 22984 | [Reset 重設](reset.webp) | 678, 76 | 282 × 150 |
| 22983 | [Reconnect to first server 切回第一台](again.webp) | 460, 247 | 370 × 197 |

![Restored after restart · 重啟後的卡片](restored.webp)

## Disk details with split terminals · 上下分割時查看磁碟容量

[Split pane test · 分割窗格測試](https://github.com/jonas7414/SSH-Glass-Monitor/actions/runs/52928606556)

The test identifies the upper SSH pane by typing `x` there. It sends `a` to the lower pane, moves the pointer over five spots on the disk row and sends `b` while the tooltip is open. Both `a` and `b` reach the lower pane. After a click through the bar, the upper SSH pane receives `c`.

測試先在上方 SSH 窗格輸入 `x`，再在下方輸入 `a`，再將游標依序停在上方卡片的用量條、用量條下緣、Disk 文字、掛載路徑與百分比上。明細顯示時輸入的 `b` 仍送到下方窗格。點擊用量條後，`c` 才送到上方窗格。

![Disk details with the lower pane active · 下方窗格輸入時查看上方磁碟容量](split.webp)
