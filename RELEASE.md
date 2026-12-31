**SSH Glass Monitor 0.2.19** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.19/README.zh-TW.md)

## Automatic SSH selection

Open an SSH terminal and the monitor chooses a client automatically. New connections and existing profiles without a saved preference try built-in SSH first. Compatible sessions share one event loop and need no separate `ssh.exe` process. Polling and the 30 FPS chart target are unchanged.

- For hashed host entries, missing or encrypted local keys and unsupported algorithms, the affected monitor switches to Windows OpenSSH. Other monitors keep their current connections. Reconnecting or using **Retry** checks compatibility again.
- Open **SSH Glass → Settings** to see the active client beside **Live**. To force Windows OpenSSH for a host, clear **Prefer built-in SSH** and choose **Save & monitor**. Previous explicit opt-outs are preserved.
- The built-in client checks an exact host key before directly reading an unencrypted OpenSSH private key from a saved path, matching IdentityFile or `~/.ssh/id_ed25519`. The plugin never stores key contents. Windows OpenSSH uses strict host verification and requires non-interactive login. Encrypted keys need an unlocked agent. A host key mismatch, rejected login or network timeout stops the attempt without switching clients.

## Eight simultaneous SSH connections

[Windows x64 test run](https://github.com/jonas7414/SSH-Glass-Monitor/actions/runs/52913900034) with eight visible test windows, real loopback SSH connections and simulated readings. Each monitor logged in once and polled every three seconds. Only the four hosts with hashed entries needed OpenSSH in the mixed test.

| Configuration | Resident `ssh.exe` processes | Private working set | System CPU | FPS per card |
| --- | ---: | ---: | ---: | ---: |
| No saved profiles | 0 | 4.07 MiB | 0.41% | 30.00 |
| Four hashed host entries | 4 | 12.68 MiB | 0.54% | 30.00 |
| Explicit Windows OpenSSH | 8 | 20.33 MiB | 0.80% | 30.00 |

The 20-second measurements after warm-up include the plugin and its SSH children. They exclude the test host and SSH servers. Results vary by machine and workload.

## Upgrade

Disable the plugin, extract the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**, refresh and enable it. Saved settings carry over. Beta.2 ZIP import can stall. OxideTerm itself stays unchanged.
