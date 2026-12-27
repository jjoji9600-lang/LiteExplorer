<p align="center"><img src="crates/app/assets/brand/arke.svg" width="88" alt="LiteExplorer logo"></p>

<h1 align="center">LiteExplorer</h1>

<p align="center"><b>A fast, lightweight Windows file explorer that stays responsive.</b><br>
Built with Rust &amp; GPU rendering, with instant Everything-style search built right in.</p>

<p align="center">
  <a href="https://github.com/jjoji9600-lang/LiteExplorer/releases"><img src="https://img.shields.io/github/v/release/jjoji9600-lang/LiteExplorer?label=release&color=2563eb" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-2563eb" alt="Windows 10 and 11">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-2563eb" alt="AGPL-3.0"></a>
</p>

<p align="center"><b>English</b> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.fr.md">Français</a> · <a href="README.ko.md">한국어</a></p>

---

## Download

| | x64 (Most PCs) | ARM64 |
| --- | --- | --- |
| **Installer (Recommended)** | [liteexplorer-setup.exe](https://github.com/jjoji9600-lang/LiteExplorer/releases/latest/download/liteexplorer-setup.exe) | [liteexplorer-arm64-setup.exe](https://github.com/jjoji9600-lang/LiteExplorer/releases/latest/download/liteexplorer-arm64-setup.exe) |
| **Portable** | [liteexplorer.exe](https://github.com/jjoji9600-lang/LiteExplorer/releases/latest/download/liteexplorer.exe) | [liteexplorer-arm64.exe](https://github.com/jjoji9600-lang/LiteExplorer/releases/latest/download/liteexplorer-arm64.exe) |

Needs Windows 10 (1809+) or Windows 11. [Browse all releases →](https://github.com/jjoji9600-lang/LiteExplorer/releases)

## Why you'll like it

- **Never freezes.** Huge folders, offline network drives, and background copy jobs won't lock up your window.
- **Instant search (`Ctrl+E`).** Find any file on your PC as you type — filter by path, regex, or exclusions, sort by match/newest/largest, preview with `Ctrl+Space`, or drag files straight out of results.
- **One-click Explorer replacement.** Open **Settings › Integration › Replace Windows File Explorer** to take over folders, `Win+E`, background mode, startup, and Start menu shortcuts in one click — no registry editing required. Switch back anytime with **Restore Explorer**.
- **Built for daily productivity.** Tabs and workspaces, split view for side-by-side browsing, Space for Quick Look previews, fast right-click menu, batch rename, undo/redo, and a Shelf for collecting files across folders.
- **Clean and private.** No ads, no accounts, no telemetry. Updates are verified with LiteExplorer's own signature key.

## Replacing Windows File Explorer

1. Open LiteExplorer and go to **Settings › Integration**.
2. Click **Replace Explorer**.
3. Want Windows File Explorer back? Click **Restore Explorer** — your previous settings are automatically restored from backup.

## FAQ

<details>
<summary><b>Windows shows a SmartScreen or security warning the first time I run it.</b></summary>

The binaries are not commercially code-signed yet, so Windows SmartScreen may ask for confirmation on first launch. Click **More info › Run anyway** if you downloaded it from this repository's official Releases page. Each release also includes SHA-256 checksums.

</details>

<details>
<summary><b>How do I uninstall it?</b></summary>

If you used the installer, uninstall from Windows **Settings › Apps**. For the portable version, open **Settings › About and updates › Remove LiteExplorer from this PC** — it automatically restores Windows File Explorer if enabled.

</details>

<details>
<summary><b>Does it modify Windows system files?</b></summary>

No. It never touches `C:\Windows\explorer.exe`. Folder and `Win+E` integration are applied safely per-user and backed up automatically so they can be cleanly undone.

</details>

## Building from source

Requires Windows 10/11, MSVC Build Tools, and Rust:

```powershell
pwsh -NoProfile -File scripts/build-liteexplorer.ps1 -Profile release-fast
pwsh -NoProfile -File scripts/install-liteexplorer.ps1 -Profile release-fast
```

Pass `-EnableTakeover` to `install-liteexplorer.ps1` to enable one-click Explorer replacement during installation.

## License

LiteExplorer is free and open-source software licensed under [AGPL-3.0](LICENSE). Modified from Arke (Copyright © 2026 Koimsurai) — see [NOTICE](NOTICE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
