**SSH Glass Monitor 0.2.14** for Windows x64 and OxideTerm 2.7.0-beta.2 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.14/README.zh-TW.md)

Hover over CPU or RAM to see the five busiest processes by CPU usage or resident memory. Each tooltip shows the PID, short process name and percentage. Clicks still reach the terminal.

![CPU preview with sample data under Wine](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.14/overlay/evidence/cpu-top.png) ![RAM preview with sample data under Wine](https://raw.githubusercontent.com/jonas7414/SSH-Glass-Monitor/v0.2.14/overlay/evidence/ram-top.png)

- Choose a host in **SSH Glass → Settings → System details**. Enable **CPU Top 5 on hover**, **RAM Top 5 on hover** or both. Try **Preview actual size** with sample data, then click **Save & monitor**. Both options default to off. Existing chart and monitoring settings carry over.
- The plugin waits for a 0.2-second hover before querying the existing monitoring connection. Windows on the same connection share a cache. Each ranking refreshes at the host’s poll interval with a minimum of three seconds. Moving away stops new requests. Command-line arguments are never read.
- CPU usage is measured over about 0.25 seconds, with 100% per logical core. RAM usage is each process’s share of total memory by RSS. The remote host needs Linux `/proc`, `awk`, `getconf` and fractional `sleep` for CPU sampling.

**Upgrade** by disabling the plugin, extracting the Windows ZIP into the existing `io.github.oxide-hud` folder under **Plugin Manager → Installed → Open Directory**, refreshing and enabling the plugin. Beta.2 ZIP import can stall.

Tests used stock Linux beta.2 with a bridge to the Windows plugin under Wine, local SSH endpoints and a controlled workload. Tests covered the two switches independently, click-through, shared results and chart sampling during a hover. Native Windows end-to-end testing with OxideTerm remains pending.
