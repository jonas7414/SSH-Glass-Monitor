**SSH Glass Monitor 0.2.18** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.18/README.zh-TW.md)

## Lower memory use with multiple monitors

Select a host under **SSH Glass → Settings → Connection**, check **Built-in SSH (lower memory)**, choose **Save & monitor**, then return to the terminal. Repeat for each eligible host. You can switch back by clearing the checkbox and saving.

- Eight independent monitors can now keep eight authenticated SSH connections inside one plugin process with no resident `ssh.exe` children. Each connection keeps its own history, poll interval and disk selection.
- The default remains Windows OpenSSH. Existing profiles and new automatic connections keep their current authentication behavior.
- Charts still target 30 FPS. Between scroll steps, the renderer updates only groups of pixels where the two cached coverage maps differ. The default SSH poll interval stays at 3 seconds.
- The optional [Windows measurement script](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.18/overlay/tools/Measure-SshGlass.ps1) reports CPU, private working set and total working set separately for the plugin and its direct SSH clients, plus their combined usage.

## Before enabling built-in SSH

The plugin checks an exact `known_hosts` entry for the host and port, then reads an unencrypted local OpenSSH private key directly. It uses a previously saved path, a matching IdentityFile or `~/.ssh/id_ed25519`. It never saves the private key contents. Keep Windows OpenSSH for SSH agents, encrypted keys, hashed host entries, host certificates or revocation lists. Keep passphrases and host verification in place.

## Upgrade

Disable the plugin, extract the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**, refresh and enable it. Saved settings carry over. Beta.2 ZIP import can stall. OxideTerm itself stays unchanged.
