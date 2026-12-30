# SSH Glass Monitor 0.1.0

[English](README.md) · **繁體中文**

Windows x64 測試版，適用官方 OxideTerm 2.7.0-beta.2 和遠端 Linux。完全獨立於舊版 A/B 修補檔。安裝包不含 OxideTerm 主程式，也不會替換它。

## 安裝

1. 確認 Windows 已安裝 OpenSSH Client，並且能用 ssh-agent 或金鑰免互動登入。只適用可直接連線的 Linux 主機。先用 Windows OpenSSH 驗證主機金鑰，核對指紋後加入 known_hosts。OxideTerm 記住的主機金鑰、密碼或私鑰不會自動共用。不要停用主機驗證。
2. 完整解壓縮到 `%APPDATA%\OxideTerm\plugins\io.github.oxide-hud\`。確認 plugin.json 直接放在該資料夾內。升級時先備份 hud.json。
3. 在該資料夾開 PowerShell，執行 `./Configure.ps1`。每個要監控的 SSH 主機各執行一次。輸入與分頁和連線設定完全相同的名稱、主機、使用者、連接埠，以及可選的金鑰檔路徑、掛載點與不透明度。請勿輸入密碼。也可直接編輯 hud.json。設定工具只寫入自己的 hud.json。
4. 在 Plugin Manager 的 Installed 按 Refresh，啟用 SSH Glass Monitor。這是本機 Rust 程序，需信任插件及允許 sessions.read。保持終端分頁名稱和主機名稱標籤一致。約 4 至 8 秒後開始顯示。可關閉 Monitor。移除時先停用，再移除 io.github.oxide-hud。
5. 要改 Disk 可重跑設定工具或修改 mount。設定每兩秒讀取，請使用 UTF-8。腳本若被組織原則限制，直接編輯設定即可。

## 設定範例

```json
{
  "opacity": 65,
  "hosts": {
    "web-01": {
      "host": "192.0.2.10",
      "port": 22,
      "username": "dev",
      "identityFile": "C:/Users/USER/.ssh/id_ed25519",
      "mount": "/data"
    }
  }
}
```

opacity 控制背景不透明度，範圍 10–100。使用 SSH Agent 或預設金鑰可移除 identityFile。可選 knownHostsFile 指定已驗證的主機金鑰清單。空白 hosts 不發起連線。若看不到浮窗，先確認名稱唯一、端點完全相符，並在 PowerShell 測試下面的命令，請代換範例值。使用 Agent 可略去 -i 及其路徑。

```powershell
ssh.exe -F none -T -o BatchMode=yes -o StrictHostKeyChecking=yes -p 22 -i C:/Users/USER/.ssh/id_ed25519 dev@192.0.2.10 "uname -s"
```

## 行為與限制

- 每個符合設定的可見 SSH Session 透過 Windows OpenSSH 建立額外連線，執行 src/sample.sh 的固定命令，每 3 秒讀取 /proc 與 df。沒有讀取 OxideTerm 密碼、共用其 SSH 傳輸或向終端輸入指令。忽略本機 ssh_config，不支援 ProxyJump、互動密碼、需互動輸入的 MFA 或非 Linux 遠端。額外連線會留下登入紀錄。僅在允許額外連線的主機上使用。
- 主程式沒有提供 HWND 與分頁的直接對照。依父程序、唯一視窗標題、SSH 節點名稱與設定的端點比對。名稱相同、單一節點有多個終端、分割窗格、隱私遮罩或分頁更名時可能隱藏。請勿把其他分頁改成相同名稱。用節點、連線及終端 ID 分開存放 60 秒歷史。長時間無資料會隱藏。
- 右下角浮層為 282 × 150 實體像素，背景透明可調，點擊穿透，不占用終端版面。磁碟顯示根目錄或 df 列出的 /dev 掛載點。網路速率加總非 lo 介面，虛擬網卡可能重複計算。Windows 高 DPI、多螢幕和原生 Windows 主程式整合尚未實測。
- beta.2 的 hostTools.runExtension 在 Linux 測試中兩次逾時，這一版沒有請求 host_tools.custom.execute。Windows 版本使用系統 OpenSSH，請留意本機程序的作業系統權限。

## 驗證範圍

- 官方未修改 Linux beta.2，兩個本機 SSH 端點。使用相同 Rust 監控邏輯的 Linux 測試版，以 X11 讀取視窗，另用測試顯示器繪圖。使用 Move to New Window 拉出 alpha，beta 留在主視窗。兩邊各自持續更新。見 evidence/detached.png 和 detached-live.png。
- Windows x64 發行執行檔在 Wine 10 下搭配 Windows OpenSSH。Win32 測試宿主回放自官方 Linux beta.2 取得的 sessions.getTree 資料，實際取樣來自兩條 SSH 連線。兩者共用同一台 Linux 測試機，因此 CPU 等數值接近。beta 的 /data 與 /backup pool 是測試服務提供的額外 df 資料。
- evidence/two.png 與 moved.png 顯示點擊穿透計數和移動縮放。左窗右下角從 (678,636) 變為 (712,791)，浮層從 (380,466) 移至 (414,621)。右窗不動。兩個同名視窗顯示零個浮層，改回不同名稱後顯示兩個，最小化一個後剩一個。evidence/disk.png 顯示切換 Disk。
- Windows 官方 beta.2 在 Wine 的 GPUI 字型初始化失敗，沒有完成 Windows 實機端到端驗收。測試宿主與 Linux 測試顯示器不會安裝到使用者電腦。

## 編譯

在此目錄執行 cargo test --locked，Windows x64 上以 cargo build --release --locked 建置。將 target/release/oxide-hud.exe 放到 bin/。examples/windows_fixture.rs 僅為 Win32 測試視窗，需在含有 bin/ 的工作目錄啟動，透過標準輸入輸出接收測試協定。
