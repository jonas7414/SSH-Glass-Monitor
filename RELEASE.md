**SSH Glass Monitor 0.2.19** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.19/README.zh-TW.md)

## Automatic SSH selection

Open an SSH terminal and the monitor chooses a client automatically. New connections and existing profiles without a saved preference try built-in SSH first. Compatible sessions share one event loop and need no separate `ssh.exe` process. Polling and the 30 FPS chart target are unchanged.

- For hashed host entries, missing or encrypted local keys and unsupported algorithms, the affected monitor switches to Windows OpenSSH. Other monitors keep their current connections. Reconnecting or using **Retry** checks compatibility again.
- Open **SSH Glass → Settings** to see the active client beside **Live**. To force Windows OpenSSH for a host, clear **Prefer built-in SSH** and choose **Save & monitor**. Previous explicit opt-outs are preserved.
- The built-in client checks an exact host key before directly reading an unencrypted OpenSSH private key from a saved path, matching IdentityFile or `~/.ssh/id_ed25519`. The plugin never stores key contents. Windows OpenSSH uses strict host verification and requires non-interactive login. Encrypted keys need an unlocked agent. A host key mismatch, rejected login or network timeout stops the attempt without switching clients.

## Upgrade

Disable the plugin, extract the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**, refresh and enable it. Saved settings carry over. Beta.2 ZIP import can stall. OxideTerm itself stays unchanged.
