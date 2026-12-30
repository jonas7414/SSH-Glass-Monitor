Download **SSH-Glass-0.2.0-Windows-x64.zip** for OxideTerm 2.7.0-beta.2. [繁體中文](https://github.com/jonas7414/oxideterm-server-status-bar/blob/v0.2.0/README.zh-TW.md)

- Select a connected SSH profile, load Linux mount points and set global opacity in **SSH Glass Settings**. Save separate disks per host. No PowerShell, JSON editing or OxideTerm patches.
- In **Plugin Manager → Installed → Open Directory**, extract the ZIP into `io.github.oxide-hud` with plugin.json directly inside. Refresh and enable. Beta.2’s Import Package preview worked but Install stalled in Linux tests.
- The settings tab opens automatically on first use and is available from the SSH Glass sidebar. Reconfigure old 0.1.0 profiles here.
- Requires direct Windows OpenSSH access with a verified host key and non-interactive key or agent authentication. Disk discovery and sampling use additional SSH connections.
- Tested settings on the official Linux beta with a Linux test build and Windows overlays under Wine with a Win32 fixture. Native Windows end-to-end testing is pending.
