# SSH Glass Monitor for OxideTerm

在 Windows 版 OxideTerm 的 SSH 終端右下角，查看 Linux 主機的 CPU、記憶體、網路收發趨勢與指定磁碟用量。半透明浮窗會跟著視窗移動，滑鼠點擊可穿透到終端。無須修改 OxideTerm 核心。

[下載 0.1.0 預覽版](https://github.com/jonas7414/oxideterm-server-status-bar/releases/tag/v0.1.0) · [詳細設定與測試範圍](overlay/README.md) · [MIT 授權](LICENSE)

![Win32 測試視窗中的兩個獨立監控浮窗](overlay/evidence/two.png)

上圖是 Wine 下的 Win32 測試視窗。分頁分離另以官方 Linux beta.2 搭配測試顯示器驗證。尚未在原生 Windows 完成端到端測試。

## 使用

需要 Windows x64、OxideTerm 2.7.0-beta.2、Windows OpenSSH Client，以及支援免互動金鑰登入的 Linux 主機。請先使用 Windows OpenSSH 核對主機指紋。

1. 從 [Releases](https://github.com/jonas7414/oxideterm-server-status-bar/releases) 下載 `SSH-Glass-0.1.0-Windows-x64.zip` 和對應的 `.sha256`，確認校驗碼。
2. 解壓至 `%APPDATA%\OxideTerm\plugins\io.github.oxide-hud\`，確認此目錄下有 `plugin.json`。
3. 在插件目錄執行 PowerShell 指令 `.\Configure.ps1`，或參考 [hud.json 範例](overlay/README.md#設定範例)。逐一設定 SSH 名稱、端點、掛載點與透明度。
4. 在 Plugin Manager 的 Installed 頁面按 Refresh，啟用 SSH Glass Monitor，開啟對應的 SSH 分頁。

每個可見的已設定工作階段會另開一條 OpenSSH 連線，每 3 秒取樣，保留最近 60 秒的曲線。Monitor 側欄可關閉。請讓分頁標題和 SSH 連線名稱一致且唯一。無法辨識視窗時會隱藏浮窗。

## 權限與連線

插件使用 `sessions.read` 比對節點及終端 ID。本機 Rust 程序會啟動 Windows OpenSSH 執行[固定取樣指令](overlay/src/sample.sh)，不讀取 OxideTerm 儲存的密碼。僅在允許額外 SSH 連線的主機啟用。停用插件即可停止取樣。

## 建置與驗證

在 Windows x64 安裝 Rust stable 和 Python 3.11 以上版本，於倉庫根目錄執行以下指令。

```powershell
cd overlay
cargo test --locked
cargo build --release --locked
python package.py
```

產物位於 `dist/`。發布流程見 [GitHub Actions](.github/workflows/release.yml)。開發參考 [OxideTerm 插件開發指南](https://github.com/AnalyseDeCircuit/oxideterm/blob/v2.7.0-beta.2/docs/user-guide/zh-Hans/plugin-development.md) 與 [官方發布指南](https://github.com/AnalyseDeCircuit/oxideterm-plugins/blob/main/docs/PUBLISHING.en.md)。
