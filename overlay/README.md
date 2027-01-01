# SSH Glass Monitor for OxideTerm

**English** · [繁體中文](README.zh-TW.md)

Monitor Linux CPU, memory, network traffic and disk usage in a click-through overlay. Choose the SSH host, poll interval, disk and opacity inside OxideTerm. No core changes, PowerShell scripts or JSON editing required.

[Windows x64 downloads and SHA-256 checksums](https://github.com/jonas7414/SSH-Glass-Monitor/releases)

## OxideTerm compatibility

v0.2.22 targets `>=2.0.13, <2.8.0`, including [stable OxideTerm 2.6.0](https://github.com/AnalyseDeCircuit/oxideterm/releases/tag/v2.6.0). Our Windows test on 2.0.10 found that sampling continued after disabling the plugin. Upgrade to 2.0.13 or later. Before uninstalling, disable SSH Glass in Plugin Manager and wait for `oxide-hud.exe` to exit.

| OxideTerm | Settings layout |
| --- | --- |
| 2.0.13–2.2.0 | Single column with plain text for longer messages |
| 2.2.1–2.3.2 | Responsive columns with simplified labels |
| 2.3.3–2.7.x | Full layout with hover text for shortened names and paths |

On **2.0.13–2.2.4**, SSH Glass asks for a second snapshot after a connection or layout event. This catches changes made while OxideTerm was handling the previous event. **Refresh sessions** in SSH Glass Settings requests a new list manually. If a session check goes unanswered or the last visible window disappears without confirmation from OxideTerm, monitoring pauses after eight seconds, checked every two seconds. Return to the terminal and refresh sessions if needed. An idle legacy host cannot answer independent polls. If there is no event or visible title change at all, the plugin cannot detect the change until the next update. After saving settings, return to the SSH tab so OxideTerm can confirm the change. Monitoring starts automatically for eligible direct sessions. The SSH poll interval and 30 FPS chart target are independent of the host version.

## Before enabling automatic monitoring

**Direct logins require approval.** In **SSH Glass → Settings**, verify the address, port and account, then choose **Allow direct SSH & save**. This allows one profile and endpoint. For a network where every host permits direct access, you can instead enable **Allow automatic direct SSH for all eligible hosts** once. Turning this off retains individual approvals. Jump and proxy rules still take priority. Migration never grants direct access.

**Stop** immediately disconnects the monitor and removes that profile’s individual approval. Resuming under global approval does not restore the individual grant. When you stop B while saving A, the plugin keeps A’s pending changes and applies B’s stop immediately.

OxideTerm can confirm a change in memory even when its file is read-only. On Stop or turning off global access, SSH Glass writes a revision to `%LOCALAPPDATA%\io.github.ssh-glass-monitor\stop-revision` and includes it in its preferences. This small file contains no host names, keys or credentials. If the revisions disagree on startup, SSH Glass pauses **all** previous approvals. Review the affected hosts and approve only those you want to monitor. If a write error appears, fix storage permissions and use **Retry save**. If both writes fail, disable the plugin before restarting to prevent old approvals taking effect. The revision file may remain after uninstall.

On polling hosts (2.2.5 and newer), a session snapshot expires after eight seconds without a fresh update. Three consecutive replies without a usable point pause sampling. Check Linux counters and use **Retry**.

After approval, a visible SSH terminal can start a second login. Monitoring continues in the background when you switch tabs. The extra connection consumes bandwidth and can appear in server audit logs. Enable this native plugin only where separate, direct logins are allowed. **Stop** ends monitoring for that profile and keeps the terminal connected. To stop every monitor, disable SSH Glass in Plugin Manager. To remove it, **wait until oxide-hud.exe has exited** in Task Manager → Details, then use the trash icon. On 2.6.0 direct removal can race with shutdown. If removal fails, check that the plugin is disabled and the process has exited, then retry removal in Plugin Manager. **Stop** alone keeps the plugin process running. You do not need to delete your SSH keys, connections or OxideTerm settings.

**Removal and reinstallation** — SSH Glass and its OpenSSH children use the Windows system directory as their working directory. They do not store preferences there. This reduces directory locks, but 2.6.0 can still try to remove a running executable. Disable the plugin and wait for it and its own SSH processes to exit before removal. Leave unrelated SSH clients running. Reinstalling the same ID requires enabling the native plugin again. OxideTerm can retain global or per-host direct SSH preferences, so eligible monitors may resume after you enable it. To prevent that, turn off global access, use **Stop** on individually approved hosts and confirm the changes were saved before removal.

| Permission | What SSH Glass uses it for |
| --- | --- |
| `events.emit` | Only on 2.0.13–2.2.4, request a fresh session snapshot after activation, layout or session changes. The plugin sends only the event name `recheck`. |
| `sessions.read` | Read SSH node, parent, terminal and connection IDs, labels, addresses, ports and usernames to match active sessions. |
| `ui.write` | Add the sidebar entry and settings tab. |
| `plugin.settings.write` | Store `glassProfiles` in plugin storage, including saved endpoints, file paths, mounts, stopped profiles, display options and the last 100 customized layouts. |

One Windows package supports all listed versions, so 2.2.5 and later also require approval for `events.emit` but use polling and never send this event. Older hosts can return a stale snapshot within one request. SSH Glass combines pending rechecks and may wait 200 ms for a new SSH connection transition. Editing display options does not trigger a recheck.

The native process runs as your Windows user. It matches OxideTerm window titles, checks pointer position for hover details and handles dragging, resizing and disk selection. A fixed script reads `/proc` and `df`. Optional **Logged-in users** reads account names, source addresses and login times from `who`. Optional CPU and RAM rankings request PIDs, short names and percentages on hover. Readings and detail results stay in memory. The plugin sends no telemetry and stores no private key contents or passwords.

**Route blocked** means SSH Glass could not establish that the session is direct. Before each new login, including fallback and **Load disks**, it checks session ancestry and reads `%USERPROFILE%\.ssh\config` and `%ProgramData%\ssh\ssh_config`. It pauses for jump sessions, matching `ProxyJump` or `ProxyCommand` rules and ambiguous routing. This includes `Include` or `Match` anywhere in either file, dynamic host names, and unreadable or oversized files. It never executes config commands. Check the route and click **Retry** after correcting the configuration. Keep monitoring off for hosts that require a tunnel or proxy. OxideTerm may omit private proxy settings from the session tree. Neither SSH client inherits the terminal's route. Windows OpenSSH runs with `-F none`, strict host key checks and agent forwarding disabled.

The [third-party notices](THIRD_PARTY_NOTICES.txt) cover Rust dependencies. Both ZIPs include the project license and these notices. Marketplace v1 is frozen. New listings and updates require a v2-capable client. The published ZIPs are available independently of catalog inclusion.

## Install on Windows x64

Starting with v0.2.22, the stable ID `io.github.ssh-glass-monitor` matches the project name. An in-place update cannot transfer permissions from the former ID.

**Moving from `io.github.oxide-hud`** (including the earlier v0.2.22 draft) — Disable the old plugin before enabling the new one. Keep the old plugin installed until you have verified the move. OxideTerm treats `io.github.ssh-glass-monitor` as a separate plugin with new permission approval. Without migration the list of stopped hosts is lost. Enabling automatic direct access could restart those monitors.

To keep preferences, **before enabling the new ID**, exit OxideTerm including the tray and back up `%APPDATA%\OxideTerm\plugin-config.json`. Download the [v0.2.22 offline settings tool](https://github.com/jonas7414/SSH-Glass-Monitor/releases/download/v0.2.22/SSH-Glass-0.2.22-Migrate.html) and its [SHA-256 file](https://github.com/jonas7414/SSH-Glass-Monitor/releases/download/v0.2.22/SSH-Glass-0.2.22-Migrate.html.sha256). The [reviewed source](https://github.com/jonas7414/SSH-Glass-Monitor/blob/09e1d0c577a3884a6b440a951866a9b87d21f71c/migration/SSH-Glass-Migrate.html) has SHA-256 `f843eb41f0eb1d712794facad7825992d666e3af07ea85d5a763ce18433ba849`. Verify the file, open it locally in Edge or Chrome and select the original file. Replace it with the downloaded copy named `plugin-config.json` while OxideTerm is still closed. Only the old `glassProfiles` preferences are copied to the new ID, including stopped hosts, key paths and card layouts. The tool leaves existing new-ID data untouched. Keep both files private. After checking the new settings, remove the disabled old plugin. To undo the move, close OxideTerm and restore the backup.

1. Install Windows OpenSSH Client. You need direct, non-interactive key or agent access and a verified host key in OpenSSH’s known_hosts. OxideTerm’s stored passwords and trust decisions are separate.
2. Disable any previous version. In **Plugin Manager → Installed → Open Directory**, create `io.github.ssh-glass-monitor` and extract the Windows ZIP into it. Check that `plugin.json` sits directly in this folder. Use **Refresh** and enable **SSH Glass Monitor**. Review the native process permissions before enabling.
3. Connect to a Linux SSH host with a unique profile name. Open **SSH Glass → Settings** and approve direct access for that host or enable automatic access as described above. Return to the SSH tab. The card appears at the top right after a few seconds.
4. To customize the card, open **SSH Glass → Settings** in the sidebar and select **SSH host**. Choose a mount in **Disk**, adjust the interval, opacity or optional details, then click **Save & monitor**.

**New connections** prefer built-in SSH and switch to Windows OpenSSH automatically when needed. They use a 3-second poll interval, a one-minute chart and the root disk `/`. The five optional features start off. Opacity follows the global setting, initially 65%. A host record is created only when you save settings or change the disk on the card.

**Stopped profiles** can be resumed with **Save & monitor** or, when approval is required, **Allow direct SSH & save**. If the host, port or username of a saved profile changes, verify the new details and save again.

**If the card is missing**, verify non-interactive Windows OpenSSH access and the server fingerprint. Open **SSH Glass → Settings** and select the host. After a failed first automatic login, fix OpenSSH access, click **Retry** and return to the SSH tab. Retry uses the current monitoring settings and leaves your edits unsaved.

**ZIP import issue** — Import Package stalled after preview on [Windows 2.6.0](https://github.com/jonas7414/SSH-Glass-Monitor/actions/runs/52924536498) and Linux 2.7.0-beta.2. Use the directory method above. The plugin ignores hud.json from 0.1.0.

## Settings

![Default settings and Stop for a new connection in stock OxideTerm Linux beta.2](evidence/settings-auto.png)

The status bar follows the selected host. **Waiting** means you need to show the SSH terminal. **Starting** means the sampler is waiting for readings. **Live** confirms recent data. **No data** offers a retry. **Review** asks you to verify a changed address, port or username. **Stopped** stays off until you save. **Unsaved** marks edits that have yet to take effect.

**Disk** lists mounts from the current readings. When the list is unavailable, **Load disks** can fetch it over a separate, short-lived Windows OpenSSH connection. The interval menu shows the chart duration beside each choice.

In **Connection**, select a host, choose **1, 2, 3, 5, 10, 15, 30 or 60 seconds** from the [**SSH poll interval** menu](evidence/settings-poll.png) and click **Save & monitor**. Each host keeps its own interval. Profiles without a saved interval use 3 seconds. Changing only the interval keeps the monitoring connection and chart history intact.

**Connection** and **Overlay** stack in narrow windows. **Saved hosts** lists eight profiles per page. **Connected** means OxideTerm has a matching SSH session. Use **Stop** on the status bar for an automatic host or in **Saved hosts** for a saved profile. This removes the saved monitoring settings for that name and leaves your SSH terminal connected.

### System details and preview

Select an **SSH host**, then choose the **System details** options you want. Each option defaults to off.

| Option | What the card shows |
| --- | --- |
| **Uptime and boot time** | Elapsed time since boot and the server’s local boot date, time and UTC offset. |
| **Load average** | Linux load averages over 1, 5 and 15 minutes, from left to right. These measure demand on the system and can exceed 1 even on a healthy multi-core host. |
| **Logged-in users** | The number of distinct accounts. Hover over the **Users** row for each login’s full account name, source IP address and login time. |
| **CPU Top 5 on hover** | Hover over CPU to rank processes by CPU time over roughly 0.25 seconds. One busy logical core counts as 100%, so a multithreaded process can exceed 100%. |
| **RAM Top 5 on hover** | Hover over RAM to rank processes by resident memory (RSS) as a percentage of total host memory. |

The inline preview updates as you edit. On Windows, **Preview actual size** shows a draggable sample card with the selected theme, opacity, disk and chart range. Both previews use local sample data. Click **Save & monitor** to apply the options to all windows for this host. Changing these fields keeps your SSH connection and chart history.

![SSH Glass Settings in stock OxideTerm Linux beta.2 with the sample preview](evidence/settings-details.png)

![Actual-size preview with example data under Wine](evidence/preview-details.png) ![SSH readings with sample login records in a Win32 test window under Wine](evidence/live-details.png)

### Top CPU and RAM processes

Enable either tooltip per host. Both default to off and leave the main readings and charts visible. Try **Preview actual size** with sample data, then click **Save & monitor** and return to your SSH terminal for live data. Hover over the CPU or RAM row to see up to five processes. Clicks pass through to the terminal. Moving away hides the tooltip.

![CPU ranking with sample data in the Windows preview under Wine](evidence/cpu-top.png) ![RAM ranking with sample data in the Windows preview under Wine](evidence/ram-top.png)

The plugin waits about 0.2 seconds before querying the existing monitoring connection. Windows sharing a connection reuse the same results. Each ranking refreshes at the host’s poll interval, at most once every three seconds. Moving away stops new queries. The server sends only PIDs, short process names and percentages. The sampler does not read command-line arguments. Rankings require Linux `/proc`, `awk` and `getconf`. CPU also requires fractional `sleep`. Only processes visible to the SSH account can appear.

### Login details

Hover over **Users** for about 0.2 seconds. The tooltip passes clicks through to the terminal and closes when you move away. Each page shows up to three sessions and advances automatically every six seconds. In this example, Alex logged in twice, so two accounts have three sessions.

![Two accounts with three logins in a Win32 test window under Wine, using sample login records](evidence/users-hover.png)

When **Logged-in users** is enabled, the existing SSH sampler reads `who` on each poll. It counts all distinct accounts and keeps up to 128 login records in memory for the tooltip. Hovering makes no extra request. The plugin does not save the records in settings or chart history. Times follow the server’s clock. A dash indicates a missing time or numeric IP. Hosts that do not record logins may report zero.

## Monitoring and disk usage

The overlay and disk menu share the same opacity and follow the OxideTerm theme. Choose **Follow system** in OxideTerm to match Windows appearance. CPU, RAM, RX and TX labels match their chart colors. The plugin adjusts low-contrast colors against the card background.

![Dark card with system details](evidence/monitor-dark.png) ![Light card with system details](evidence/monitor-light.png)

_0.2.16 under Wine with a local SSH test host and sample login records. The disk examples below use simulated readings from 0.2.8._

- **Switch disks** by clicking the arrow before **Disk** and choosing a mount point. The arrow appears when multiple mounts are available. A check mark shows the current selection. The plugin saves your choice per host without reconnecting to SSH.
- **Check capacity** by hovering over the disk label, mount path, bar or percentage for about 0.2 seconds. This also works in the disk menu. In a split terminal, you can hover over the card in the upper pane while typing in the lower one. The tooltip shows the full mount path, **Used**, **Available** and **Total**. Long paths wrap. The tooltip passes clicks through and disappears when you move away.
- The **usage bar** shows the theme’s success color below 70%, warning color at 70–89% and error color at 90% or above. Missing readings show an empty track and a dash.

Watch the 12-second demo in [dark mode](https://github.com/jonas7414/SSH-Glass-Monitor/blob/main/overlay/evidence/ssh-glass-demo-dark.gif) or [light mode](https://github.com/jonas7414/SSH-Glass-Monitor/blob/main/overlay/evidence/ssh-glass-demo-light.gif).

| Feature | Dark | Light |
| --- | --- | --- |
| Overlay | ![Root filesystem at 47% usage · dark](evidence/ssh-glass-panel-dark.png) | ![Root filesystem at 47% usage · light](evidence/ssh-glass-panel-light.png) |
| Disk menu | ![Usage for /, /data and /backup · dark](evidence/ssh-glass-menu-dark.png) | ![Usage for /, /data and /backup · light](evidence/ssh-glass-menu-light.png) |
| Capacity tooltip | ![/backup with 92 GiB used, 8 GiB available and 100 GiB total · dark](evidence/ssh-glass-capacity-dark.png) | ![/backup with 92 GiB used, 8 GiB available and 100 GiB total · light](evidence/ssh-glass-capacity-light.png) |

The menu refreshes with each sample and lists the root filesystem and mounts backed by `/dev` devices. Scroll or use the arrow keys to browse, Enter to select and Esc to close. Charts and usage keep updating while the menu is open. If the set of mounts changes, the menu closes so a different disk cannot move under the pointer.

The tooltip uses the same `df -Pk` sample without extra SSH requests. Available space excludes reserved blocks, so it can be less than the total minus the used space.

## One host in multiple windows

1. Open a second terminal on the same SSH node with **Host & session → New Terminal**.
2. Right-click its tab and select **Split & window → Move to New Window**. Both windows show the same readings and chart history. Drag either six-dot handle to move just that card.
3. Choose **Return to Main Window** to dock the tab. The original card keeps its position and the charts continue scrolling.

The windows share one monitoring SSH connection, poll interval and disk selection. A new window starts at the top right with the history already collected. Different SSH nodes keep separate readings. Use a distinct profile name for each node.

**Multiple windows** with the same SSH node and connection ID share one rendered card. The plugin draws the charts once per frame at a target of 30 FPS. Each window keeps its own position and click targets. When the last card for a connection is hidden, the plugin frees the bitmap and drawing cache. Sampling and up to 20 minutes of history continue while the SSH connection remains active. Separate connections keep independent samples and histories even if the IP address matches.

![Two alpha windows with the second card dragged down](evidence/same-server-drag.png)

_Win32 test windows under Wine, using the live session tree from [stock Linux beta.2](evidence/same-server-linux.png). See [before dragging](evidence/same-server.png) and [after docking](evidence/reattached.png)._

## Charts and background sampling

The time range is **20 × the host’s SSH poll interval**. The overlay shows the range in its header. With a 60-second interval, `Last 20m` covers the last 20 minutes.

| Poll interval | 1 s | 2 s | 3 s (default) | 5 s | 10 s | 15 s | 30 s | 60 s |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Chart range | 20s | 40s | 1m | 1m40s | 3m20s | 5m | 10m | 20m |

![Three-second polling with a one-minute chart](evidence/chart-1m.png) ![One-minute polling with about eight minutes of data on a twenty-minute chart](evidence/chart-20m.png)

_The second monitor has collected about eight minutes of data. New charts fill from the right as readings arrive._

Each active connection keeps up to 20 minutes of readings in memory. Changing the interval rescales the existing data at the next reading. The plugin never requests older data from the server. At startup it takes two readings about one second apart to calculate rates, then uses the saved interval. Charts scroll locally at a target of **30 FPS**. Numbers show the last measurement. Animation stops when all overlays are hidden.

**Split panes** on the same SSH node share one overlay per window. Splitting vertically or horizontally, switching focus or closing either pane keeps the history and the monitoring connection. OxideTerm adds a pane count such as `lab (2)` automatically. Leave the original profile name unchanged. A combined tab with different hosts cannot be reliably mapped to the focused pane. Use separate tabs or windows for those hosts.

Switching tabs hides the overlay while existing monitors keep sampling active SSH sessions. The overlay returns automatically when you switch back. Disconnecting or clicking **Stop** ends monitoring. New logins and retries only start when the matching tab is visible.

## Move and resize the overlay

The default position leaves room for the right toolbar and the tabs. The card follows the window and accounts for Windows display scaling. If the window gets too small, the card shrinks to fit or hides until space is available. This does not overwrite your preferred size.

- **Move** by dragging the six dots in the top right.
- **Resize** by dragging the lower-left corner left or down to enlarge, right or up to shrink. The card keeps its proportions. Width ranges from 212 to 508 logical pixels.
- **Reset** by right-clicking the six dots. This restores the default position and size for that server.

Releasing the mouse saves the layout automatically in plugin storage. The last 100 customized servers are identified by SSH host and port. Different accounts and profile names on the same endpoint share the saved layout. Open windows can still be moved independently. A newly opened card starts with the most recently saved layout. Moving a sample preview leaves the server layout unchanged.

Clicks pass through the readings and charts. The two handles and the disk selector accept input.

[Windows screenshots](evidence/layout-260/README.md) · [Disk details with split terminals](evidence/layout-260/split.webp) · [Size and position after restart](evidence/layout-260/restored.webp)

![The default card leaves space for the right toolbar](evidence/layout-260/default.webp)

## Automatic SSH selection

New connections and saved profiles without an explicit preference use **Prefer built-in SSH** by default. After approving direct access, the plugin chooses the SSH client automatically. Compatible monitors share one event loop without starting `ssh.exe`. Each keeps its own authentication, readings and history. The chart target stays at 30 FPS.

**SSH Glass → Settings** shows **Built-in SSH**, **OpenSSH · fallback** or **Windows OpenSSH** beside **Live**. To always use Windows OpenSSH for a specific host, clear **Prefer built-in SSH** under **Connection** and click **Save & monitor**. A migrated opt-out stays in effect.

**Key access**. The plugin verifies an exact hostname or IP entry in `known_hosts` (use `[host]:port` for nonstandard ports) before reading an unencrypted local OpenSSH private key directly. It uses a saved path, a matching IdentityFile or `~/.ssh/id_ed25519`. It never stores private key contents.

**Automatic fallback**. If the host is recorded only by a hashed name, the local key is absent or encrypted, or the SSH algorithms are incompatible, Windows OpenSSH takes over for that connection. It still requires a trusted host and non-interactive access, such as an unlocked agent. The choice is temporary. Changing the disk or poll interval keeps the connection. Reconnecting or clicking **Retry** checks compatibility again. A host key mismatch, authentication rejection or network timeout ends the attempt without switching clients.

**To measure Windows resource usage**, wait until the cards are stable and run [Measure-SshGlass.ps1](https://github.com/jonas7414/SSH-Glass-Monitor/blob/main/overlay/tools/Measure-SshGlass.ps1). It samples `oxide-hud.exe` and its direct `ssh.exe` children for 20 seconds. Use `-HudId` to select one plugin PID. `CorePct` is relative to one logical processor and `SystemPct` to the whole machine. `PrivateMiB` measures the average private working set. `WorkingSetMiB` includes shared pages and can count them multiple times. Plugin use requires no script.

## Automatic SSH keys

Both SSH clients and **Load disks** look for one matching IdentityFile in `%USERPROFILE%\.ssh\config`. Use a literal Host or a simple HostName alias matching the session address, with matching User and Port when specified. Absolute and ~/ paths are supported. Wildcard blocks do not select a key. For direct routes with conflicting keys or no match, the built-in client checks the default id_ed25519 path. Windows OpenSSH uses its agent and default keys. SSH Glass does not scan private keys or execute config commands. Verify the host fingerprint in OpenSSH first.

OxideTerm beta.2 hides its saved key paths. A key available only in OxideTerm cannot be reused. To clear a migrated key path, click **Use auto key** and **Save & monitor**.

## How it works

The native Rust plugin requests `sessions.read`, `events.emit`, `ui.write` and `plugin.settings.write` for session matching, legacy refresh, controls and persistent plugin storage. Each eligible visible SSH node starts a separate monitoring connection that runs a fixed script at the selected interval. Keep the tab title identical to the profile name. The Monitor panel may stay closed.

We opened, detached and docked two terminals on stock Linux beta.2. A test bridge forwarded the plugin protocol to the Windows executable under Wine and mirrored the window count in a Win32 test host. One OpenSSH sampler read Linux metrics throughout. The test bridge is separate from the plugin. That detached-window test used a bridge. The Windows installer tests cover split panes in one window.

## Behavior and limits

- The plugin starts a separate monitoring connection for each eligible visible SSH node. A fixed script reads `/proc` and `df` at the configured interval. The extra login may appear in server logs. The plugin does not read stored OxideTerm passwords or type into the terminal. Only the identity mapping described above is used. ProxyJump, interactive passwords and interactive MFA are unsupported.
- OxideTerm does not expose a direct mapping from tabs to native window handles. The plugin matches the parent process, window title, node label and configured endpoint. It counts visible panes across windows against the terminal IDs on that node. Conflicting profile names, too few terminal IDs, privacy masking or renamed tabs can hide the overlay. Avoid naming unrelated tabs after SSH profiles.
- The overlay measures 282 × 150 logical pixels by default and grows to 282 × 230 with all four detail rows. It keeps separate histories by SSH node and connection ID. Stale readings disappear. Disk usage covers the root filesystem and mounts backed by devices under `/dev`. Network rates sum all interfaces except `lo`, so virtual interfaces can double-count traffic.
- The beta.2 `hostTools.runExtension` API timed out twice in Linux tests. The plugin does not request `host_tools.custom.execute`. Review native plugins carefully because they run with your local user permissions.

## Build

Run `cargo test --locked` and `cargo build --release --locked` on Windows x64. Copy `target/release/oxide-hud.exe` to `bin/`. The Win32 fixture in `examples/windows_fixture.rs` expects a working directory containing `bin/` and test protocol frames on standard input and output.

After changing Cargo.lock, run `python tools/notices.py` and review the generated notices.
