# Taskbar resource strip

**Intent:** read CPU, memory, disk and network at a glance, without touching the mouse. Very small, very minimal.

## Approaches

| Option | Trade-off |
|---|---|
| A. Tray icon + tooltip | Smallest; exact numbers only on hover |
| B. Tray icon + click panel | Supported Windows APIs only; numbers one click away |
| **C. Always-visible strip (picked)** | Numbers always on screen; Windows 11 has no taskbar API for this, so it is a topmost window over the taskbar |

## Design

```
CPU 38%  DSK 17%
MEM 62%  NET ↓5.2M ↑400K   [tray icons] [clock]
```

- Native Rust on the Win32 API, no crates, one self-contained exe, one instance. The first version was C#/WinForms; its runtime alone took about 48 MB, so it was replaced.
- Next to no footprint: under 2 MB of private memory. Polls only known disks and adapters (rescans every 10 s), redraws only when the text changes, and takes no readings while hidden.
- Two text rows on a transparent background, on the taskbar of every monitor, immediately left of its notification area or clock. Text follows the light/dark taskbar theme and display scaling.
- Refreshes once a second.
- CPU, memory and disk turn red at 90% or more.
- Right-click: "Start with Windows" (HKCU Run key) and "Exit".

| Metric | Source |
|---|---|
| CPU | `GetSystemTimes` |
| Memory | `GlobalMemoryStatusEx` |
| Disk | `IOCTL_DISK_PERFORMANCE`, active time of the busiest physical disk |
| Network | `GetIfEntry2`, bytes/s summed over physical adapters, so VPN and virtual switches are not counted twice |

## Window behaviour

- Goes back above the taskbar whenever the taskbar is raised over it.
- Each strip hides on its own while a fullscreen app covers its taskbar, wherever the focus is, and while an auto-hidden taskbar is off screen.
- Adds and removes strips as monitors come and go or Explorer restarts.
- Never takes focus and is absent from Alt+Tab.

## Non-goals

History, graphs, per-process data, settings UI, vertical taskbars.
