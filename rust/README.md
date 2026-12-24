<div align="center">

<img src="brand/logo.png" width="130" alt="Lumen Player logo">

# Lumen Player

**An airy movie & series player for Windows** 🎬✨
written in Rust, with automatic HDR, no account and no telemetry.

[![Release](https://img.shields.io/github/v/release/samuelthomask/lumen-player?style=for-the-badge&color=0a84ff&label=Download)](../../releases/latest)
[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-5e5ce6?style=for-the-badge&logo=windows11&logoColor=white)](#-install)
[![Rust](https://img.shields.io/badge/Rust-100%25%20native-64d2ff?style=for-the-badge&logo=rust&logoColor=white)](#-build)
[![HDR](https://img.shields.io/badge/HDR-automatic-ff9f0a?style=for-the-badge)](#-features)
[![License](https://img.shields.io/badge/License-GPL--3.0-30d158?style=for-the-badge)](LICENSE.txt)

🇨🇿 [Česká verze / Czech version](README.cs.md)

</div>

> [!WARNING]
> **This is not a guide for downloading illegal content.** Lumen Player is only a player and provides no content. Use only content you have the right to watch. You are responsible for third-party addons and services.

![Lumen Player](docs/screenshots/home.png)

## 📸 Screenshots

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/detail.png" alt=""><br><sub>🎞️ <b>Detail</b>: sources right next to the film, no extra panels</sub></td>
    <td width="50%"><img src="docs/screenshots/discover.png" alt=""><br><sub>🧭 <b>Discover</b> by catalog and genre</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/player.png" alt=""><br><sub>🎬 <b>Player</b> with see-through controls that hide themselves</sub></td>
    <td width="50%"><img src="docs/screenshots/addons.png" alt=""><br><sub>🧩 <b>Addons</b>: paste the address, done</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/library.png" alt=""><br><sub>📚 <b>Library</b> stored only on your computer</sub></td>
    <td width="50%"><img src="docs/screenshots/settings.png" alt=""><br><sub>🎨 <b>Look</b>: colours, size, transparency</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/light.png" alt=""><br><sub>☀️ <b>Light theme</b></sub></td>
    <td width="50%"><img src="docs/screenshots/update.png" alt=""><br><sub>🔄 <b>Updates</b> in one click, right in the app</sub></td>
  </tr>
</table>

<sub>The films in the screenshots are fictional, their artwork was drawn for this page.</sub>

## ✨ Features

### 🎨 Look & feel
- **The film fills the window.** Its artwork is the background of the whole app and changes smoothly as you hover over posters.
- **Dock at the bottom**, nothing on the left. Its own rounded window without the Windows frame.
- Dark, black, grey and **light theme**, eight colours, interface size in percent, animations can be turned off.

### 🎬 Player & HDR
- Video is played by **mpv** with hardware decoding, subtitle and audio track menus.
- 🌈 **Automatic HDR**: Windows HDR is switched on for fullscreen HDR video and restored afterwards.
- See-through controls: you choose the transparency, size and how fast they hide.

### 🧩 Addons & sources
- Add an addon by pasting its address. **Nothing is preinstalled.**
- Quality and Czech language filters, the best matching sources come first.
- Plays **direct links**. It does not play torrents by itself.

### 🔄 Updates
- A new version is announced right in the app. Click **Update**: it downloads, gets verified and the app restarts itself.

## 💻 Requirements

Windows 10 or 11 (64-bit). Nothing else to install. An HDR display only if you want HDR.

## 🚀 Install

1. Download **[`Lumen-Player-Setup.exe`](../../releases/latest/download/Lumen-Player-Setup.exe)**.
2. Run it. The file is not code-signed, so Windows SmartScreen may warn you: *More info → Run anyway*.
3. Start **Lumen Player** from the desktop or the Start menu.

![Installer](docs/screenshots/installer.png)

It installs side by side with the original [Lumen](https://github.com/samuelthomask/lumen), they do not affect each other. Uninstall it in *Settings → Apps*.

## 🍿 How to get content

Lumen Player is empty after installation. Paste the address of an addon you use in **Addons**. You can also paste a direct video link into search. The TMDB movie and series catalog is enabled with a free key in **Settings**.

## 🔒 Privacy

No account, no telemetry. The app connects only to the addons you add, TMDB, image and video servers, and GitHub to check for a new version. Your library and settings live in `%LOCALAPPDATA%\LumenRust`; addon addresses and keys are encrypted there.

## 🛠 Build

On Windows with Rust 1.97 or newer:

```powershell
cargo test --workspace
cargo build --release -p lumen
```

`libmpv-2.dll` must be next to the program, see [THIRD-PARTY-SOURCES.md](THIRD-PARTY-SOURCES.md). The installer is built by `installer/build.ps1`, the full recipe is in [`build.yml`](.github/workflows/build.yml).

## 📄 License

GPL-3.0 or later, see [LICENSE.txt](LICENSE.txt). Interface: [Slint](https://slint.dev), video [mpv](https://mpv.io), font Inter (OFL). This product uses the TMDB API but is not endorsed or certified by TMDB.

<div align="center">

Made with 💙 by **Samuel Thomas Konečný** · [Instagram](https://www.instagram.com/samuelthomasko)

</div>
