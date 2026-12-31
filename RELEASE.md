**SSH Glass Monitor 0.2.21** for Windows x64 · [繁體中文](https://github.com/jonas7414/SSH-Glass-Monitor/blob/v0.2.21/README.zh-TW.md)

## Position and size per server

The default overlay sits below the tabs and clear of the right toolbar. Resizing the terminal or changing Windows display scaling keeps the card inside the available space.

- Drag the six dots to move the card.
- Drag the lower-left corner left or down to enlarge it, right or up to shrink it. The card keeps its proportions.
- Right-click the dots to reset the current server to the default position and size.

Release the mouse to save. The plugin remembers the last 100 customized SSH endpoints by host and port. Accounts using the same endpoint share this preference. Open windows can still be adjusted independently. Moving or resizing the overlay keeps the current SSH connection and chart history.

## Disk details in split terminals

Keep typing in the lower pane while hovering over the disk label, mount, usage bar or percentage in the upper pane. The tooltip shows the full path, used space, available space and total capacity. Clicks pass through to the terminal. The card also clears the split pane header.

[Windows screenshots](https://github.com/jonas7414/SSH-Glass-Monitor/tree/v0.2.21/overlay/evidence/layout-260) · [GitHub Actions verification](https://github.com/jonas7414/SSH-Glass-Monitor/actions/runs/52928606556)

The official Windows x64 installer for OxideTerm 2.6.0 was tested on five display resolutions from 1024 × 768 to 1920 × 1080 at 100% scaling. Two local SSH endpoints supplied live Windows counters.

## Install or upgrade

Disable the previous plugin. Open **Plugin Manager → Installed → Open Directory** and extract the Windows ZIP into `io.github.oxide-hud` with `plugin.json` directly inside this folder. Refresh and enable SSH Glass Monitor. Existing settings carry over.

The [stock 2.6.0 ZIP importer](https://github.com/jonas7414/SSH-Glass-Monitor/actions/runs/52924536498) can stall after preview. The folder method requires no changes to OxideTerm.
