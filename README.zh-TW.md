# SSH Glass Monitor for OxideTerm

[English](README.md) · **繁體中文**

用可穿透點擊的半透明浮窗查看 Linux 主機的 CPU、記憶體、網路流量和磁碟用量。直接在 OxideTerm 選主機、磁碟與不透明度，免改核心、免執行 PowerShell、免編輯 JSON。

[下載 Windows x64 v0.2.0](https://github.com/jonas7414/oxideterm-server-status-bar/releases/download/v0.2.0/SSH-Glass-0.2.0-Windows-x64.zip) · [校驗碼](https://github.com/jonas7414/oxideterm-server-status-bar/releases/tag/v0.2.0) · [詳細說明與測試](overlay/README.zh-TW.md)

![原版 Linux beta.2 設定頁實測](overlay/evidence/reopened.png)

## 安裝到 OxideTerm 2.7.0-beta.2

1. 確認 Windows OpenSSH Client 能透過金鑰或 SSH Agent 直接登入 Linux，並已在 OpenSSH 的 known_hosts 驗證主機金鑰。插件無法沿用 OxideTerm 儲存的密碼與信任紀錄。
2. 先停用舊版。在 **Plugin Manager → Installed → Open Directory** 建立 `io.github.oxide-hud` 資料夾，將 Windows ZIP 解壓到裡面，確認第一層就有 `plugin.json`。按 **Refresh**，確認權限並啟用 **SSH Glass Monitor**。
3. 連線到 Linux SSH 主機。請使用唯一的連線名稱，每個節點開一個終端。首次啟用會自動開啟 **SSH Glass Settings**，之後可從側欄 **SSH Glass** 進入。beta.2 的一般插件詳情頁無法嵌入動態選單，因此使用插件分頁。
4. 選 **SSH host**。可選填私鑰和 known_hosts 的檔案路徑。按 **Load disks**，選 **Disk**，調整所有主機共用的 **Overlay opacity**（10% 到 100%）。按 **Save and monitor** 後切回終端。每台主機可各自設定，按 **Stop monitoring** 可移除該筆設定。

**beta.2 匯入限制** — 原版 Linux 測試兩次都能預覽 ZIP，但按 Install 後會停在安裝中，請使用上面的解壓方式。從 0.1.0 升級請重新選主機，新版不讀取舊的 hud.json。

## 運作方式

Rust 原生插件透過 `sessions.read` 比對工作階段、`ui.write` 建立設定頁，並用 `plugin.settings.write` 保存設定。讀取磁碟會短暫連線。每個可見且已設定的終端會額外建立一條 SSH 連線，每三秒取樣。請維持分頁標題與連線名稱一致。可以關閉 Monitor 面板。

![Wine 下的兩個 Win32 測試視窗](overlay/evidence/windows-020.png)

設定頁使用原版 Linux beta.2 搭配測試版插件驗證。浮窗使用 Wine 和 Win32 測試宿主驗證，尚未完成原生 Windows 端到端測試。
