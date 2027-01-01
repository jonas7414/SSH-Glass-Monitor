# SSH Glass Monitor for OxideTerm

[English](README.md) · **繁體中文**

用可穿透點擊的半透明浮窗查看 Linux 主機的 CPU、記憶體、網路流量和磁碟用量。直接在 OxideTerm 選主機、取樣間隔、磁碟與不透明度，免改核心、免執行 PowerShell、免編輯 JSON。

[Windows x64 下載與 SHA-256 校驗碼](https://github.com/jonas7414/SSH-Glass-Monitor/releases)

## OxideTerm 相容性

v0.2.22 的相容範圍為 `>=2.0.13, <2.8.0`，包含 [OxideTerm 2.6.0 穩定版](https://github.com/AnalyseDeCircuit/oxideterm/releases/tag/v2.6.0)。在 2.0.10 實測中，停用外掛後額外 SSH 連線仍在取樣。請先升級到 2.0.13 或更新版本。移除前請先在外掛管理器停用 SSH Glass，並等候 `oxide-hud.exe` 退出。

| OxideTerm 版本 | 設定頁排版 |
| --- | --- |
| 2.0.13–2.2.0 | 單欄，較長的訊息獨立顯示 |
| 2.2.1–2.3.2 | 依視窗寬度切換單欄或雙欄，使用簡化的文字標籤 |
| 2.3.3–2.7.x | 完整排版，滑鼠移到縮短的名稱或路徑可查看全文 |

**2.0.13–2.2.4** 會在處理連線或分頁變更事件後再查一次工作階段，補上事件處理期間的變化。也可在 SSH Glass 設定頁按 **Refresh sessions** 手動重新同步。若查詢沒有回覆，或最後一個可見視窗消失且主程式未確認連線仍在，外掛會在逾時 8 秒後暫停監控，每 2 秒檢查一次。需要時請重新整理並切回終端。舊版主程式閒置時無法回答外掛的定時查詢。如果完全沒有事件，視窗標題也沒改變，外掛要等下一次更新才能偵測變化。儲存設定後，請切回 SSH 分頁，讓 OxideTerm 完成確認。開啟符合直連條件的 SSH 終端後就會自動監控，各版都保留原有的取樣間隔與 30 FPS 曲線目標。

## 啟用自動監控前

**直連需要授權。** 在 **SSH Glass → Settings** 核對主機、連接埠和帳號，按 **Allow direct SSH & save** 允許該組連線設定。若所有主機都允許直連，也可以一次勾選 **Allow automatic direct SSH for all eligible hosts**，後續符合條件的新連線就會自動監控。取消勾選會保留個別授權。跳板與代理阻擋規則仍然生效。搬移舊設定不會授予直連權限。

按 **Stop** 會立即停止取樣並撤銷該主機的個別授權。在全域授權下恢復監控，不會自動恢復個別授權。儲存 A 時停止 B，會保留 A 待確認的修改，並立即停止 B。

即使設定檔是唯讀，OxideTerm 仍可能回傳記憶體中的新值。停止監控或關閉全域直連時，外掛會在偏好設定與 `%LOCALAPPDATA%\io.github.ssh-glass-monitor\stop-revision` 各記錄一份版本記號。這個小檔案不含主機名稱、金鑰或帳密，解除安裝後可能留在電腦。若啟動時記號不符，外掛會暫停沿用**所有舊授權**，請核對主機後再逐一允許直連。若看到寫入錯誤，請修正儲存權限後按 **Retry save**。若兩處都無法寫入，請在重啟前停用外掛，避免舊授權再次生效。

2.2.5 起使用輪詢，工作階段清單超過 8 秒未更新會暫停監控。連續三次回覆都沒有有效曲線點時，請檢查 Linux 計數資料，再按 **Retry**。

授權後，顯示 SSH 終端時，外掛可能自動建立第二條 SSH 連線。 切到其他分頁後，背景取樣仍會使用網路流量，伺服器也可能留下額外登入紀錄。請只在允許額外直連的環境啟用。選取 **Stop** 可停止該主機的監控並保持終端連線。在外掛管理器停用 SSH Glass 可停止所有監控。**先在工作管理員的「詳細資料」確認 oxide-hud.exe 已退出，再按垃圾桶移除**。2.6.0 直接移除時可能在程序退出前就開始刪檔。若失敗，請先確認已停用且程序已結束，再從外掛管理器重試。只按 **Stop** 仍會保留外掛程序。無須刪除 SSH 金鑰、連線或 OxideTerm 設定。

**移除與重裝**　外掛與其啟動的 OpenSSH 使用 Windows 系統目錄作為工作目錄，不在該處寫入設定。這可以減少安裝目錄被占用的情況，但 2.6.0 仍可能在執行檔退出前嘗試刪檔。停用後請等候外掛與其啟動的 SSH 程序退出，再移除。請勿結束其他 SSH 連線。同一 ID 重裝需重新啟用原生外掛。主程式可能保留全域或個別主機的直連偏好，重新啟用後符合條件的主機可能恢復取樣。若不希望沿用，請在移除前取消全域直連、對個別授權主機按 **Stop** 並確認儲存成功。

| 權限 | 用途 |
| --- | --- |
| `events.emit` | 僅 2.0.13–2.2.4 使用外掛專屬的 `recheck` 通知，在啟用或工作階段、版面異動後補查連線清單。只傳送事件名稱。 |
| `sessions.read` | 讀取 SSH 節點、上層節點、終端與連線 ID、標籤、主機、連接埠及帳號，配對使用中的連線。 |
| `ui.write` | 建立側欄入口及設定分頁。 |
| `plugin.settings.write` | 在外掛儲存區的 `glassProfiles` 保存端點、檔案路徑、掛載點、停用清單、顯示選項與最近 100 個自訂版面。 |

同一份 Windows 安裝包支援所有列出的版本，因此 2.2.5 以上也會要求授予 `events.emit`，但這些版本採定時查詢，不會發送此事件。舊版在一次請求內看到的清單可能已過期。外掛會合併尚待處理的補查，只有新進入連線中的 SSH 節點可能等候 200 毫秒。更改顯示選項不會觸發補查。

原生程序使用目前 Windows 帳號的權限，比對 OxideTerm 視窗標題，依游標位置顯示明細，並處理拖曳、縮放與磁碟選擇。固定腳本讀取 `/proc` 和 `df`。選用的 **Logged-in users** 會從 `who` 取得帳號、來源位址及登入時間。開啟 CPU 或 RAM 排名後，游標移入才會要求 PID、程序短名稱及使用率。取樣與明細只留在記憶體，不傳送遙測資料，也不儲存私鑰內容或密碼。

**Route blocked** 表示外掛無法確認能否直接連線。每次新登入前，包括切換 SSH 用戶端和 **Load disks**，外掛會檢查上層節點、`%USERPROFILE%\.ssh\config` 和 `%ProgramData%\ssh\ssh_config`。若有跳板、符合的 `ProxyJump` 或 `ProxyCommand` 規則，或路由無法判定，就會暫停監控。任一檔案內有 `Include`、`Match`、動態主機名稱，或檔案過大、無法讀取，也會暫停。外掛不執行設定檔中的指令。確認路由並修正設定後可按 **Retry**。OxideTerm 的工作階段清單可能省略私有代理設定，兩種 SSH 用戶端都無法沿用終端的路由。需要隧道或代理的主機請保持停用。Windows OpenSSH 使用 `-F none`，嚴格驗證主機金鑰，並停用 Agent 轉送。

兩份 ZIP 都包含專案授權及 Rust 相依套件的[第三方授權聲明](THIRD_PARTY_NOTICES.txt)。官方市場 v1 已凍結，新上架項目與更新需使用支援 v2 的用戶端。下載已發布的 ZIP 不受市場收錄狀態影響。

## Windows x64 安裝方式

v0.2.22 起使用與專案名稱一致的固定識別碼 `io.github.ssh-glass-monitor`。舊版無法透過一般更新自動搬移授權。

**從 `io.github.oxide-hud` 升級**（含較早的 v0.2.22 草稿）　先停用舊版，確認搬移成功前請勿解除安裝。OxideTerm 會將 `io.github.ssh-glass-monitor` 視為獨立外掛，必須重新授權。若未搬移停止清單就開啟自動直連，先前按過 **Stop** 的主機可能恢復監控。

如要保留偏好，請在**啟用新 ID 前**完全退出 OxideTerm（含系統匣），備份 `%APPDATA%\OxideTerm\plugin-config.json`。下載 [v0.2.22 離線搬移工具](https://github.com/jonas7414/SSH-Glass-Monitor/releases/download/v0.2.22/SSH-Glass-0.2.22-Migrate.html) 和 [SHA-256 校驗檔](https://github.com/jonas7414/SSH-Glass-Monitor/releases/download/v0.2.22/SSH-Glass-0.2.22-Migrate.html.sha256)。[受測原始碼](https://github.com/jonas7414/SSH-Glass-Monitor/blob/09e1d0c577a3884a6b440a951866a9b87d21f71c/migration/SSH-Glass-Migrate.html) 的 SHA-256 為 `f843eb41f0eb1d712794facad7825992d666e3af07ea85d5a763ce18433ba849`。確認一致後，用 Edge 或 Chrome 開啟下載的 HTML，選取原檔。保持 OxideTerm 關閉，用下載的副本取代原檔，檔名須為 `plugin-config.json`。工具只將舊版 `glassProfiles` 下的偏好複製到新 ID，包含停止監控清單、金鑰路徑及卡片配置。新 ID 已有資料時會停止。兩份檔案都請保密。確認新設定後再移除已停用的舊版。如需還原，關閉 OxideTerm 後放回備份。

1. 確認 Windows OpenSSH Client 能透過金鑰或 SSH Agent 直接登入 Linux，並已在 OpenSSH 的 known_hosts 驗證主機金鑰。插件無法沿用 OxideTerm 儲存的密碼與信任紀錄。
2. 先停用舊版。在 **Plugin Manager → Installed → Open Directory** 建立 `io.github.ssh-glass-monitor` 資料夾，將 Windows ZIP 解壓到裡面，確認第一層就有 `plugin.json`。按 **Refresh**，確認權限並啟用 **SSH Glass Monitor**。
3. 連上名稱唯一的 Linux SSH 主機。在 **SSH Glass → Settings** 允許該主機直連，或依上方說明開啟自動監控。回到 SSH 終端，幾秒後右上角會顯示監控卡片。
4. 想調整時，從側欄開啟 **SSH Glass → Settings**，選擇 **SSH host**。可從 **Disk** 直接選磁碟，或調整取樣間隔、不透明度和選用資訊，再按 **Save & monitor**。

**新連線預設值**　優先使用內建 SSH，不相容時自動切換至 Windows OpenSSH。每 3 秒取樣，曲線顯示最近 1 分鐘，磁碟選擇根目錄 `/`，五項選用資訊預設關閉。不透明度沿用所有主機的共用設定，初始值為 65%。只有儲存設定或從卡片切換磁碟才會新增主機紀錄。

**停止監控**　按 **Stop** 會記住該連線名稱。要恢復時，請按 **Save & monitor**，若需重新授權則按 **Allow direct SSH & save**。若同名設定的主機、連接埠或帳號有變，請先確認新資料再儲存。

**沒有出現卡片時**　確認 Windows OpenSSH 可直接登入，且已核對主機指紋。開啟 **SSH Glass → Settings**，選擇對應主機查看狀態。若首次自動登入失敗，請排除問題後按 **Retry**，再切回 SSH 終端。重試會沿用目前的監控設定，不會儲存編輯中的內容。

**ZIP 匯入限制**　原版 [Windows 2.6.0](https://github.com/jonas7414/SSH-Glass-Monitor/actions/runs/52924536498) 與 Linux 2.7.0-beta.2 能預覽 ZIP，但按 Install 後會停在安裝中，請使用上面的解壓方式。新版不讀取 0.1.0 的 hud.json。

## 設定頁

![新連線的預設值與停止監控按鈕，原版 OxideTerm Linux beta.2](evidence/settings-auto.png)

狀態列會跟著選取的主機更新。**Waiting** 表示要先切回 SSH 終端，**Starting** 表示正在等待首批資料，**Live** 表示已收到近期讀數。**No data** 時可重試。**Review** 提醒你核對變動的位址、連接埠或帳號，**Stopped** 表示已停止監控。看到 **Unsaved** 表示修改還沒生效。

**Disk** 會沿用目前的監控資料列出掛載點。沒有即時清單時，可按 **Load disks** 另外透過 Windows OpenSSH 建立短暫連線讀取。取樣選單會在每個間隔旁標出曲線涵蓋的時間。

在 **Connection** 選擇主機，從 [**SSH poll interval** 下拉選單](evidence/settings-poll.png) 選擇 **1、2、3、5、10、15、30 或 60 秒**，再按 **Save & monitor**。每台主機各自保存間隔，未設定的主機沿用 3 秒。只改間隔時會沿用現有監控連線，圖表歷史也會保留。

**Connection** 和 **Overlay** 在窄視窗會自動排成單欄。**Saved hosts** 每頁顯示 8 台主機。**Connected** 表示 OxideTerm 中有相符的 SSH 工作階段。自動監控的主機可在頂端狀態列按 **Stop**，已儲存的主機則在 **Saved hosts** 按 **Stop**。這會移除該主機的監控設定，原有 SSH 終端會保持連線。

### 系統資訊與樣式預覽

選好 **SSH host**，即可在 **System details** 個別勾選下列選項。所有選項預設都關閉。

| 選項 | 浮窗顯示內容 |
| --- | --- |
| **Uptime and boot time** | 開機至今的運行時間，以及伺服器當地的開機日期、時間與 UTC 時差。 |
| **Load average** | 從左到右依序為最近 1、5、15 分鐘的 Linux 平均負載。數字代表系統的工作需求，多核心主機即使負載超過 1 也可能運作正常。 |
| **Logged-in users** | 平常只顯示不同登入帳號的人數。滑鼠移到 **Users** 這一列可查看每次登入的完整帳號、來源 IP 與登入時間。 |
| **CPU Top 5 on hover** | 滑鼠停在 CPU 列時，列出最近約 0.25 秒內 CPU 使用率最高的 5 個程序。單一邏輯核心滿載為 100%，多執行緒程序可能超過 100%。 |
| **RAM Top 5 on hover** | 滑鼠停在 RAM 列時，列出常駐記憶體（RSS）用量最高的 5 個程序，百分比為各自占主機總記憶體的比例。 |

勾選後，設定頁會立即更新預覽。在 Windows 按 **Preview actual size**，還能用可拖曳的原尺寸浮窗查看主題、不透明度、磁碟與曲線時間範圍。兩種預覽都使用本機範例資料。按 **Save & monitor** 後，同一主機的所有視窗會套用這些選項，沿用現有監控連線與曲線歷史。

![原版 OxideTerm Linux beta.2 的設定頁與範例預覽](evidence/settings-details.png)

![Wine 下的原尺寸範例預覽](evidence/preview-details.png) ![Wine 下的 Win32 測試視窗顯示 SSH 取樣與範例登入紀錄](evidence/live-details.png)

### CPU 與 RAM 程序排行榜

兩個開關可依主機分別設定，預設關閉。關閉時數字和曲線照常顯示。勾選後按 **Preview actual size**，將滑鼠停在 CPU 或 RAM 列即可用範例資料試看。按 **Save & monitor** 後，切回 SSH 終端查看實際資料。提示窗可穿透點擊，移開滑鼠即隱藏。

![CPU 前五名範例，Wine 下的 Windows 預覽](evidence/cpu-top.png) ![RAM 前五名範例，Wine 下的 Windows 預覽](evidence/ram-top.png)

滑鼠停留約 0.2 秒才會透過既有的 SSH 監控連線查詢。共用連線的視窗也共用快取，CPU 和 RAM 各自按主機取樣間隔更新，最短為 3 秒。移開後停止發出新查詢。遠端只回傳最多 5 筆 PID、程序短名稱與使用率，不讀取命令列參數。排行榜需要 Linux 的 `/proc`、`awk` 和 `getconf`，CPU 另需支援小數秒的 `sleep`。只能列出 SSH 帳號可讀取的程序。

### 登入明細

滑鼠移到 **Users** 這一列約 0.2 秒就會顯示明細。點擊會穿透到終端，游標移開後提示便會消失。每頁最多顯示 3 筆，超過時每 6 秒自動換頁。下圖中，`alex` 登入了兩次，因此 2 個帳號共有 3 筆登入紀錄。

![在 Wine 的 Win32 測試視窗使用範例登入紀錄，顯示兩個帳號與三筆登入明細](evidence/users-hover.png)

只有開啟 **Logged-in users** 才會在原有的 SSH 取樣中執行 `who`。人數統計涵蓋所有不重複的帳號，提示最多保留 128 筆登入明細。資料只放在記憶體，不寫入設定或曲線歷史，滑鼠移入時也不會額外發送請求。登入時間採伺服器當地時間，缺少 IP 或時間時會顯示「—」。部分容器與伺服器未記錄登入狀態，即使已連線也可能回報 0 人。

## 監控浮窗與磁碟用量

浮窗和磁碟選單共用不透明度設定，配色跟隨 OxideTerm 主題。選擇「跟隨系統」後，兩者會隨 Windows 切換深淺色。CPU、RAM、RX、TX 標籤會和各自的曲線同色，若和卡片背景的對比過低，插件會調整顏色。

![深色卡片與系統資訊](evidence/monitor-dark.png) ![淺色卡片與系統資訊](evidence/monitor-light.png)

_0.2.16 在 Wine 下連線到本機 SSH 測試主機，使用範例登入紀錄。下方磁碟操作示範沿用 0.2.8 的模擬數據。_

- **切換磁碟**　有多個掛載點時，點 **Disk** 左側的箭頭，再選取路徑。勾號代表目前的選擇。插件會記住每台主機的選擇，無須重新登入 SSH。
- **查看容量**　將滑鼠停在 **Disk** 列的文字、掛載路徑、用量條或百分比上約 0.2 秒，即可查看完整掛載路徑、已用空間（Used）、可用空間（Available）與總容量（Total）。長路徑會自動換行。上下分割時，即使正在下方窗格輸入，也可以直接移到上方卡片查看。提示不攔截點擊，移開滑鼠就會收起。
- **判讀顏色**　使用率低於 70% 時顯示主題的正常色，70–89% 使用警告色，90% 起使用錯誤色。缺少讀數時顯示空條與「—」。

觀看 12 秒操作示範（[深色](https://github.com/jonas7414/SSH-Glass-Monitor/blob/main/overlay/evidence/ssh-glass-demo-dark.gif) · [淺色](https://github.com/jonas7414/SSH-Glass-Monitor/blob/main/overlay/evidence/ssh-glass-demo-light.gif)）。

| 功能 | 深色 | 淺色 |
| --- | --- | --- |
| 監控浮窗 | ![根目錄使用率 47% · 深色](evidence/ssh-glass-panel-dark.png) | ![根目錄使用率 47% · 淺色](evidence/ssh-glass-panel-light.png) |
| 磁碟選單 | ![列出 /、/data 和 /backup 的使用率 · 深色](evidence/ssh-glass-menu-dark.png) | ![列出 /、/data 和 /backup 的使用率 · 淺色](evidence/ssh-glass-menu-light.png) |
| 容量提示 | ![/backup 已用 92 GiB，可用 8 GiB，總容量 100 GiB · 深色](evidence/ssh-glass-capacity-dark.png) | ![/backup 已用 92 GiB，可用 8 GiB，總容量 100 GiB · 淺色](evidence/ssh-glass-capacity-light.png) |

選單列出根目錄和 `/dev` 裝置的掛載點，並隨每次取樣更新。可用滾輪或方向鍵瀏覽，按 Enter 選取，按 Esc 關閉。選單開啟時，曲線與磁碟用量會持續更新。若掛載點新增或移除，選單會自動關閉，避免誤選。

容量提示直接使用同一次 `df -Pk` 取樣，不會額外發送 SSH 請求。可用空間已扣除檔案系統保留的空間，因此可能小於總容量減去已用空間的差額。

## 同一台主機開多個獨立視窗

1. 在同一個 SSH 節點上，從 **Host & session → New Terminal** 開啟第二個終端。
2. 在新分頁上按右鍵，選 **Split & window → Move to New Window**。兩個視窗各自顯示一張卡片，數值和曲線同步。拖曳六點把手只會移動該視窗的卡片。
3. 按 **Return to Main Window** 把分頁移回主視窗。原本的卡片會留在原位，曲線持續更新。

同一個 SSH 節點的視窗共用一條監控連線、取樣間隔和磁碟選擇。新視窗的卡片預設在右上角，會直接顯示已累積的歷史資料。不同 SSH 節點各自取樣，請為每個節點設定不同的名稱。

**多視窗效能**　同一個 SSH 節點與連線 ID 的視窗會共用一份卡片圖像。曲線維持每秒 30 幀的目標，每幀只繪製一次，各視窗的拖曳位置和點擊區仍獨立。最後一張卡片隱藏時會釋放圖像和繪圖快取。只要 SSH 連線仍在，背景就會照原間隔取樣並保留最近 20 分鐘的歷史。不同連線各自維護取樣和歷史，即使 IP 相同也會分開監控。

![同一台 alpha 主機的兩個視窗，右側卡片已向下移動](evidence/same-server-drag.png)

_這是 Wine 下的 Win32 測試視窗，使用[原版 Linux beta.2 視窗](evidence/same-server-linux.png)即時回報的 SSH 工作階段資料。另見[拖曳前](evidence/same-server.png)和[合併後](evidence/reattached.png)。_

## 曲線與背景取樣

曲線的時間範圍會自動設為**該主機 SSH 取樣間隔的 20 倍**。每 60 秒取樣一次時，浮窗右上角會顯示 `Last 20m`，代表最近 20 分鐘。

| 取樣間隔 | 1 秒 | 2 秒 | 3 秒（預設） | 5 秒 | 10 秒 | 15 秒 | 30 秒 | 60 秒 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 曲線範圍 | 20s | 40s | 1m | 1m40s | 3m20s | 5m | 10m | 20m |

![每 3 秒取樣，顯示最近 1 分鐘](evidence/chart-1m.png) ![每 60 秒取樣，20 分鐘的圖表已累積約 8 分鐘資料](evidence/chart-20m.png)

_第二張圖已累積約 8 分鐘的資料。剛開始監控時，曲線會從右側逐漸填滿。_

每條監控連線各自在記憶體保留最近 20 分鐘的讀數。更改間隔後，下次取樣會按新範圍重畫已有資料，不會向主機補抓過去的資料。開始監控時會先以約 1 秒的間隔讀取兩次計數器來計算速率，接著按設定取樣。曲線在本機以 **30 FPS** 為目標平滑捲動，數字顯示最新實測值。所有浮窗隱藏時，動畫會暫停。

**分割窗格**時，同一個視窗內的同主機窗格共用一張監控卡片。上下或左右分割、切換焦點、關閉任一窗格，都會保留原本的曲線與監控連線。OxideTerm 會自動加上窗格數量，例如 `125 (2)`，不必手動更名。若把不同主機合併在同一分頁，插件無法可靠辨識焦點所在的主機，建議改用不同分頁或獨立視窗。

切到其他分頁時，浮窗會隱藏，已開始監控的 SSH 工作階段會繼續取樣。切回原分頁時，浮窗會自動恢復。斷線或按 **Stop** 就會停止監控。只有對應的終端分頁在畫面上時，插件才會發起或重試連線。

## 移動與縮放卡片

卡片預設在終端右上角，會為右側工具列和分頁列保留空間，並隨視窗大小和 Windows 顯示比例調整。視窗過小時會暫時縮小或隱藏卡片，放大視窗後會恢復原本的偏好。

- **移動**　按住右上角六點把手拖曳。
- **縮放**　拖曳左下角的斜線，向左或向下放大，向右或向上縮小。卡片會等比例縮放，寬度可調整為 212 到 508 個邏輯像素。
- **重設**　右鍵點六點把手，恢復該伺服器的預設位置和大小。

放開滑鼠後會自動儲存，最多保留最近調整的 100 台伺服器。外掛以 SSH 主機與連接埠辨識伺服器，同一端點的不同帳號和連線名稱共用記憶。已開啟的視窗仍可各自調整，新開的卡片會套用最近一次儲存的配置。拖曳範例預覽不會更改伺服器的配置。

數值和曲線仍可穿透點擊，只有兩個把手與磁碟選單會接收操作。

[查看 Windows 實測截圖](evidence/layout-260/README.md) · [上下分割與磁碟容量明細](evidence/layout-260/split.webp) · [重啟後保留大小和位置](evidence/layout-260/restored.webp)

![卡片避開了右側工具列](evidence/layout-260/default.webp)

## 自動選擇 SSH 連線方式

新連線和未指定模式的舊設定預設勾選 **Prefer built-in SSH**，授權直連後會自動選擇 SSH 用戶端。相容的連線在外掛內共用事件迴圈，無須啟動 `ssh.exe`。各連線獨立驗證、取樣並保留歷史資料，曲線目標維持 30 FPS。

在 **SSH Glass → Settings** 選擇主機，**Live** 旁會顯示 **Built-in SSH**（內建）、**OpenSSH · fallback**（自動切換）或 **Windows OpenSSH**（指定使用）。若要固定使用 Windows OpenSSH，在 **Connection** 取消勾選 **Prefer built-in SSH**，再按 **Save & monitor**。已搬移的設定會保留這項選擇。

**金鑰與信任**　外掛先核對 `known_hosts` 裡的明文主機名稱或 IP。非 22 埠要有 `[主機]:連接埠` 紀錄。驗證成功後，外掛才直接讀取本機未加密的 OpenSSH 私鑰，依序使用已存的路徑、相符的 IdentityFile 或 `~/.ssh/id_ed25519`，不保存私鑰內容。

**自動切換**　若只有雜湊主機名稱、找不到本機金鑰、私鑰已加密或演算法不相容，該連線會自動改用 Windows OpenSSH。仍須通過主機驗證，並能以非互動方式登入，例如使用已解鎖的 SSH Agent。切換不會寫入主機設定，調整磁碟或取樣間隔也不會重連。重新連線或按 **Retry** 會重新判斷。主機金鑰不符、登入遭拒或連線逾時，會停止該次嘗試。

**選用的 Windows 量測工具**　等卡片穩定後，執行 [Measure-SshGlass.ps1](https://github.com/jonas7414/SSH-Glass-Monitor/blob/main/overlay/tools/Measure-SshGlass.ps1)。預設量測 20 秒，僅計入 `oxide-hud.exe` 和它直接啟動的 `ssh.exe`。可用 `-HudId` 指定外掛 PID。`CorePct` 以單一邏輯核心為基準，`SystemPct` 以整台電腦為基準。`PrivateMiB` 為平均常駐私有記憶體，`WorkingSetMiB` 會重複計入共用頁面。使用外掛不需要執行此工具。

## 自動選擇 SSH 金鑰

兩種 SSH 連線方式和 **Load disks** 都會比對 `%USERPROFILE%\.ssh\config` 的 IdentityFile。支援明確的 Host 或 HostName 指向該位址的簡單別名，若有 User、Port 也須相符。支援絕對路徑和 ~/ 路徑。不從萬用字元區段選取金鑰。通過路由檢查後，若多把金鑰衝突或無相符設定，內建 SSH 會檢查預設的 id_ed25519 路徑，Windows OpenSSH 會使用 Agent 或預設金鑰。插件不掃描私鑰，也不執行設定檔中的指令。仍須由 OpenSSH 驗證主機指紋。

OxideTerm beta.2 會隱藏已存的金鑰路徑，因此無法使用只存在 OxideTerm 的金鑰。若要清除搬移過來的手動路徑並改用自動模式，按 **Use auto key** 再按 **Save & monitor**。

## 運作方式

Rust 原生插件透過 `sessions.read` 比對工作階段、`events.emit` 重新同步舊版清單、`ui.write` 建立設定頁，並用 `plugin.settings.write` 保存設定。插件會為符合條件的可見 SSH 節點另開一條監控連線，按各主機設定的間隔取樣。請維持分頁標題與連線名稱一致。可以關閉 Monitor 面板。

在原版 Linux beta.2 實際開啟、拉出和合併分頁。測試程式將插件通訊轉送到 Wine 下的 Windows 執行檔，並依實際視窗數量建立 Win32 測試視窗。全程只有一條 OpenSSH 監控連線讀取 Linux 數據。測試程式不隨插件安裝。原生 Windows 端到端測試尚未完成。

## 行為與限制

- 每個符合條件的可見 SSH 節點會透過內建 SSH 或 Windows OpenSSH 建立額外連線，執行 src/sample.sh 的固定命令，按設定的間隔讀取 `/proc` 與 `df`。沒有讀取 OxideTerm 密碼、共用其 SSH 傳輸或向終端輸入指令。只比對上述 OpenSSH 金鑰設定，不支援 ProxyJump、互動密碼、需互動輸入的 MFA 或非 Linux 遠端。額外連線會留下登入紀錄。僅在允許額外連線的主機上使用。
- 主程式沒有提供 HWND 與分頁的直接對照。插件會比對父程序、視窗標題、SSH 節點名稱與設定的端點，並核對所有視窗的可見窗格總數與該節點的終端 ID 數量。節點名稱衝突、終端 ID 數量不足、隱私遮罩或分頁更名時可能隱藏卡片。請勿把其他分頁改成相同名稱。用 SSH 節點與連線 ID 分開存放歷史資料。長時間無資料會隱藏。
- 右上角浮窗預設為 282 × 150 邏輯像素，開啟全部資訊後增高至 282 × 230。背景透明可調，把手和磁碟箭頭以外的區域可穿透點擊，不占用終端版面。磁碟顯示根目錄或 df 列出的 /dev 掛載點。網路速率加總非 lo 介面，虛擬網卡可能重複計算。
- beta.2 的 hostTools.runExtension 在 Linux 測試中兩次逾時，這一版沒有請求 host_tools.custom.execute。請留意本機程序的作業系統權限。

## 編譯

在此目錄執行 cargo test --locked，Windows x64 上以 cargo build --release --locked 建置。將 target/release/oxide-hud.exe 放到 bin/。examples/windows_fixture.rs 僅為 Win32 測試視窗，需在含有 bin/ 的工作目錄啟動，透過標準輸入輸出接收測試協定。

更新 Cargo.lock 後請執行 `python tools/notices.py` 並核對授權文件。
