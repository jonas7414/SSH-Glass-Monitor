Windows x64 預覽版，適用於 OxideTerm 2.7.0-beta.2 和 Linux 遠端主機。

下載 `Windows-x64.zip` 結尾的安裝包，核對同名 SHA-256 檔案，依照[安裝與設定指南](https://github.com/jonas7414/oxideterm-server-status-bar/blob/v0.1.0/overlay/README.md) 啟用。無須修改 OxideTerm 核心。

- 半透明浮窗支援滑鼠穿透，隨視窗移動和縮放。
- CPU、RAM、RX、TX 使用固定寬度的 60 秒曲線。各主機可指定磁碟掛載點。
- 需要唯一的 SSH 分頁名稱、`sessions.read` 權限與可免互動登入的 Windows OpenSSH。每個符合設定的可見工作階段會另開一條取樣連線。

已分別使用 Wine 下的 Win32 測試視窗及官方 Linux beta.2 驗證。尚未完成原生 Windows 與 OxideTerm 的端到端測試。
