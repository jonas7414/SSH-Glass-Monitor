**SSH Glass Monitor 0.2.18** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.18/README.zh-TW.md)

## Lower memory use with multiple monitors

Select a host under **SSH Glass → Settings → Connection**, check **Built-in SSH (lower memory)**, choose **Save & monitor**, then return to the terminal. Repeat for each eligible host. You can switch back by clearing the checkbox and saving.

- Eight independent monitors can now keep eight authenticated SSH connections inside one plugin process with no resident `ssh.exe` children. Each connection keeps its own history, poll interval and disk selection.
- The default remains Windows OpenSSH. Existing profiles and new automatic connections keep their current authentication behavior.
- Charts still target 30 FPS. Between scroll steps, the renderer updates only groups of pixels where the two cached coverage maps differ. The default SSH poll interval stays at 3 seconds.
- The optional [Windows measurement script](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.18/overlay/tools/Measure-SshGlass.ps1) reports CPU, private working set and total working set separately for the plugin and its direct SSH clients, plus their combined usage.

## Eight independent SSH connections on Windows

[Windows x64 benchmark](https://github.com/jonas7414/SSH-Glass-Monitor/actions/runs/52911000297) · 8 visible test windows · 8 distinct loopback SSH ports · 3-second polling · 20 seconds per mode after warm-up.

| Mode | Processes measured | Private working set | Working set | System CPU | FPS per card |
| --- | --- | ---: | ---: | ---: | ---: |
| Windows OpenSSH | Plugin only | 3.33 MiB | 13.07 MiB | 0.67% | 30.00 |
| Windows OpenSSH | 8 SSH clients | 17.14 MiB | 85.39 MiB | 0.00% | — |
| Windows OpenSSH | Combined | 20.47 MiB | 98.45 MiB | 0.67% | 30.00 |
| Built-in SSH | Combined, plugin only | 4.62 MiB | 14.92 MiB | 0.29% | 30.00 |

In this run, built-in SSH reduced the combined private working set by **77.4%**. The Windows working set sum can double-count shared pages. Totals use unrounded counters. The SSH clients registered 0.00% at this sampling resolution. CPU results are a short steady-state observation and exclude connection startup.

The test used real SSH connections with synthetic metric replies. It counted successful chart presentations in a test build. OxideTerm, the test host and the SSH servers are excluded. The comparison covers two modes of 0.2.18. Actual use varies by machine and workload.

## Before enabling built-in SSH

The plugin checks an exact `known_hosts` entry for the host and port, then reads an unencrypted local OpenSSH private key directly. It uses a previously saved path, a matching IdentityFile or `~/.ssh/id_ed25519`. It never saves the private key contents. Keep Windows OpenSSH for SSH agents, encrypted keys, hashed host entries, host certificates or revocation lists. Keep passphrases and host verification in place.

## Upgrade

Disable the plugin, extract the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**, refresh and enable it. Saved settings carry over. Beta.2 ZIP import can stall. OxideTerm itself stays unchanged.
