# SSH Glass Monitor for OxideTerm

**English** · [繁體中文](README.zh-TW.md)

Monitor Linux CPU, memory, network traffic and disk usage in a click-through overlay. Choose the SSH host, disk and opacity inside OxideTerm. No core changes, PowerShell scripts or JSON editing required.

[Download v0.2.8 for Windows x64](https://github.com/jonas7414/SSH-Glass-Monitor/releases/download/v0.2.8/SSH-Glass-0.2.8-Windows-x64.zip) · [Checksums](https://github.com/jonas7414/SSH-Glass-Monitor/releases/tag/v0.2.8) · [Details and testing](overlay/README.md)

![GitHub Dark](overlay/evidence/panel-dark.png) ![Code Light](overlay/evidence/panel-light.png)

## Install on OxideTerm 2.7.0-beta.2

1. Install Windows OpenSSH Client. You need direct, non-interactive key or agent access and a verified host key in OpenSSH’s known_hosts. OxideTerm’s stored passwords and trust decisions are separate.
2. Disable any previous version. In **Plugin Manager → Installed → Open Directory**, create `io.github.oxide-hud` and extract the Windows ZIP into it. Check that `plugin.json` sits directly in this folder. Use **Refresh** and enable **SSH Glass Monitor**. Review the native process permissions before enabling.
3. Connect to a Linux SSH profile with a unique name and one terminal. **SSH Glass Settings** opens on first activation. Reopen it from **SSH Glass → Settings** in the sidebar. This is a plugin tab. Beta.2 does not expose dynamic controls on the generic plugin details page.
4. Select **SSH host**. SSH key selection is automatic. Only a custom known_hosts path is optional. Click **Load disks**, select **Disk** and set **Opacity** (10–100%, shared by all hosts). Click **Save & monitor**, then switch back to the terminal. Repeat for each host. Use **Stop** to remove a saved profile.

**Beta.2 import issue** — Import Package recognized the ZIP preview but stalled on Install in both Linux tests. Use the directory method above. Upgrading from 0.1.0 requires selecting your hosts again. The plugin ignores the old hud.json.

## Settings

**Connection** and **Overlay** stack in narrow windows. **Saved hosts** lists eight profiles per page. Hover over a shortened name or path to see the full text. **Connected** means OxideTerm has a matching SSH session. **Stop** removes only that monitoring profile and leaves the SSH session open.

![Settings on OxideTerm Linux beta.2 using a test build and simulated host data](overlay/evidence/settings.png)

## Check capacity and switch disks

The overlay follows the active OxideTerm application theme, including system appearance changes when **Follow system** is on. **Disk** shows the mount point, a horizontal usage bar and the measured percentage. The bar uses the theme’s success color below 70%, warning color at 70–89% and error color from 90%. Missing readings show an empty track and a dash.

Hover over a **Disk bar** on the overlay or in the menu for about 0.2 seconds to see the full mount path, **Used**, **Available** and **Total**. Long paths wrap. Available space comes from the same `df -Pk` sample and excludes reserved blocks. The tooltip disappears when you move away. It passes clicks through and makes no extra SSH requests.

![Disk capacity on hover](overlay/evidence/disk-hover.png)

With two or more eligible mount points, click the arrow before **Disk**. The menu shows usage and checks the selected path. Choosing a row updates the display immediately and saves the selection for this profile. No additional SSH login is needed. The menu shares the overlay’s theme and opacity. While it is open, usage and charts keep updating in every window. Scroll or use the arrow keys to browse, Enter to select and Esc to close. If the set of mounts changes, the menu closes so a different disk cannot move under the pointer.

Charts scroll locally at a target of **30 FPS** over a 60-second window. SSH still samples **every 3 seconds**. Only the lines animate between readings. The numbers show the latest measured values. The plugin updates just the chart area when the rest of the overlay stays the same and stops animating when all overlays are hidden.

Switching tabs hides the overlay while existing monitors keep sampling active SSH sessions. The overlay returns automatically when you switch back. Disconnecting or clicking **Stop** ends monitoring. New logins and retries only start when the matching tab is visible.

The list refreshes with each sample. It includes the root filesystem and mounts backed by /dev devices. With one mount the arrow disappears. Only the arrow and drag handle intercept clicks.

## Move the overlay

The overlay starts at the top right below the tabs. **Drag the six-dot handle** to reposition it. **Right-click the handle** to reset. Clicks on the chart and values pass through to the terminal. Each window keeps its own position while the plugin runs. Closing the window or restarting the plugin resets it.

![One overlay moved while the other remained at the top right](overlay/evidence/dragged.png)

## Automatic SSH keys

Both **Load disks** and monitoring look for one matching IdentityFile in `%USERPROFILE%\.ssh\config`. Use a literal Host or a simple HostName alias matching the session address, with matching User and Port when specified. Absolute and ~/ paths are supported. Wildcards and Match blocks are skipped. Include, conflicting keys or no match leave authentication to OpenSSH's agent and default keys. SSH Glass does not scan private keys or execute config commands. Verify the host fingerprint in OpenSSH first.

OxideTerm beta.2 hides its saved key paths. A key available only in OxideTerm cannot be reused. Existing 0.2.0 overrides are preserved until you click **Use auto key** and **Save & monitor**.

## How it works

The native Rust plugin requests `sessions.read`, `ui.write` and `plugin.settings.write` for session matching, controls and persistent plugin storage. Loading disks starts a short OpenSSH connection. Each configured visible session uses a separate SSH login for a fixed sampling script every three seconds. Keep the tab title identical to the profile name. The Monitor panel may stay closed.

Theme changes were verified in stock Linux beta.2. The Windows overlay screenshots use a Win32 test host under Wine, theme colors from OxideTerm and simulated readings delivered over SSH. Native Windows end-to-end verification is pending.
