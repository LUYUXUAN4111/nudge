# 提个醒 · Nudge

[简体中文](README.md) | **English**

A resident desktop reminder utility (Windows, macOS-friendly) built with Tauri 2 + Svelte 5.
It tracks how long you have been at the computer and, when it is time, slides a small card in from the edge of your screen: drink water, stand up, rest your eyes, clock out...

<p align="center">
  <img src="docs/img/main.png" width="320" alt="Main window" />
</p>

## Features

### Three kinds of reminders, one list

- **Interval**: remind after a stretch of computer use (resets when you are away or monitoring is paused).
- **Scheduled**: every day or on chosen weekdays at a set time.
- **One-time**: once at a set date and time, then archived automatically.

The list has "All / Interval / Scheduled / One-time" tabs, and each item shows a live countdown and progress bar. Interval reminders can have a **daily goal** (for example 8 glasses of water): tap "Done" to count, and once you hit the goal it stays quiet for the day.

### Adding a reminder

Tap "Add" in the top right, pick a type, write a title, choose an icon and set the time, then save. The demo below creates a one-time reminder: pick a date and time, save, and it shows up under the "One-time" tab.

<p align="center">
  <img src="docs/img/list.gif" width="320" alt="Adding a one-time reminder" />
</p>

### Lives in the tray, pops up when due

Closing the window keeps it running in the tray. When a reminder is due, a small card slides in from your chosen screen edge: tap the button to mark it done (and count it), or snooze it for 10 minutes.

<p align="center">
  <img src="docs/img/remind.gif" width="420" alt="Reminder popup" />
</p>

### More

- **Away detection**: the timer resets after you have been idle or locked the screen for too long. Set it globally, or override it per reminder (the per-reminder setting wins).
- **Do not disturb in fullscreen**: reminders wait during fullscreen apps, games, presentations and videos, and fullscreen counts as being present.
- **Reminder position**: drag the card anywhere and pick the monitor; global setting with per-reminder override.
- **Archive**: finished one-time reminders are archived, can be cleared in one click, or auto-deleted after N days.
- **Sound**: five synthesized tones with volume control and preview.
- **Languages**: 简体中文, 繁體中文, English, 日本語, 한국어, Français, Deutsch, Русский, Español, Português, or follow the system.
- **Launch at login, auto update** (checks GitHub Releases; installs only when you click "Update now").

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
