# LiteExplorer documentation

Start with the [README](../README.md); these pages go into more detail. LiteExplorer is a modified
version of the upstream Arke project; the upstream attribution, historical names and internal
compatibility names are explained in the README.

## Using LiteExplorer

| Page | What it covers |
| --- | --- |
| [Questions and known limitations](faq.md) ([简体中文](faq.zh-CN.md)) | Things that work differently than you might expect, and what to do about them |
| [Features](features.md) | Everything LiteExplorer does, area by area, including the instant search overlay (`Ctrl+E`) |
| [Keyboard guide](keyboard.md) | Every default shortcut, written to be read with a screen reader, including `Ctrl+E` for the instant search overlay |
| [Search syntax](search.md) | The instant overlay and tab search: `path:`, `!path:`, `regex:`, `!` exclusions, OR groups with a vertical bar, `path:downloads !path:tmp`, the 100-hit limit and viewing all results in a tab |
| [What LiteExplorer changes on your system](system-changes.md) | Every file and registry key LiteExplorer writes, the real data folders (`%APPDATA%\LiteExplorer`, `%LOCALAPPDATA%\LiteExplorer`), and how each is undone |
| [What LiteExplorer won't do](what-arke-wont-do.md) | Requests that are settled, why, and what to use instead |
| [The NTFS change journal](change-journal.md) | How whole-computer search keeps up with changes, and when it can't |
| [Integration API](integration.md) | How launchers and scripts read what LiteExplorer shows and ask it to open folders (`liteexplorer.exe --api`) |

## Reporting and helping

| Page | What it covers |
| --- | --- |
| [Contributing](../CONTRIBUTING.md) | Issues, translations, and why pull requests are closed for now |
| [Security](../SECURITY.md) | Official downloads, and how to report a security problem privately |

## Working on LiteExplorer

| Page | What it covers |
| --- | --- |
| [Architecture](architecture.md) | How the crates are split and the rules that keep them apart |
| [Design rules](design.md) | Colors, sizes, motion, focus and wording, as the code has them |
| [Welcome page presets](onboarding-presets.md) | What each way of working offered on the welcome page sets, and where that comes from |
| [Benchmarks](benchmarks.md) | How the README's performance numbers were measured (on the earlier Arke 0.14 release) |

Some file names and internal identifiers keep the upstream name Arke for compatibility and
attribution: the crate names `arke-*`, the documentation file `what-arke-wont-do.md`, the log file
`arke.log`, the tag stream `arke.tags` and the Windows service name `ArkeIndex`.
