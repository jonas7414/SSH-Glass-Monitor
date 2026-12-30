**SSH Glass Monitor 0.2.1** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.1/README.zh-TW.md)

- SSH key selection is automatic for disk discovery and monitoring. No private key path entry is needed. The plugin checks simple matching OpenSSH IdentityFile entries, otherwise OpenSSH uses its agent and default keys.
- Previous manual overrides remain active until you select **Use automatic SSH key instead of saved key** and save.
- OxideTerm-only credentials remain private. A verified OpenSSH host key and non-interactive key access are required.
- Disable the previous version, extract the Windows ZIP to the io.github.oxide-hud folder in **Plugin Manager → Open Directory**, refresh and enable. Beta.2 ZIP import can stall.
- Tested with two distinct keys, two SSH endpoints and disk discovery in a Win32 test host under Wine. Native Windows end-to-end testing remains pending.
