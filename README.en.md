# Nudge · 提个醒

[简体中文](README.md) | **English**

A lightweight reminder app that lives in your system tray (Windows, with macOS in mind), built with Tauri 2 + Svelte 5.
It tracks how long you have been at the computer and slides a small card in from the screen edge when it is time: drink water, stand up, rest your eyes, clock out…

<p align="center">
  <img src="docs/img/en-main.png" width="300" alt="Main window" />
  <img src="docs/img/en-new.png" width="300" alt="New reminder" />
  <img src="docs/img/en-settings.png" width="300" alt="Settings" />
</p>

## Features

- **Three kinds of reminders**: interval (after a stretch of computer use), scheduled (daily or on chosen weekdays), and one-time (specific date and time, archived automatically afterwards).
- **Daily goal**: give an interval reminder a target (e.g. 8 glasses of water a day). Tap "done" to count; once reached you are left alone until tomorrow, with a small celebration.
- **Away detection**: the timer resets after you have been idle or locked the screen for too long. Set it globally, or override it per reminder (the per-reminder setting wins).
- **Do not disturb in fullscreen**: reminders wait during fullscreen apps, games, presentations and videos, and fullscreen counts as being present.
- **Reminder position**: drag the card anywhere and pick the monitor; global setting with per-reminder override.
- **Sound**: five synthesized tones with volume control and preview.
- **Reminder list**: All / Interval / Scheduled / One-time tabs with live countdowns and progress bars, plus how long you have been at the computer.
- **Archive**: finished one-time reminders are archived, can be cleared in one click, and optionally auto-deleted after N days.
- **Look and feel**: dark mode, three font sizes, bundled LXGW WenKai font.
- **Languages**: 简体中文, 繁體中文, English, 日本語, 한국어, Français, Deutsch, Русский, Español, Português, or follow the system.
- **Tray, launch at login, auto update** (checks GitHub Releases; installs only when you click "Update now").

## Download

Get the installer from [Releases](https://github.com/LUYUXUAN4111/nudge/releases).

## Development

```powershell
npm install
npm run tauri dev      # run in development
npm run tauri build    # build (NSIS installer on Windows)
```

Requires Node 20+ and Rust (MSVC toolchain). See [RELEASING.md](RELEASING.md) for the release process.

## License

The bundled font is LXGW WenKai (SIL OFL 1.1); see `src/fonts/LICENSE-LXGW-WenKai.txt`.
