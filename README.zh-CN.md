<p align="center"><img src="crates/app/assets/brand/arke.svg" width="88" alt="LiteExplorer 标志"></p>

<h1 align="center">LiteExplorer</h1>

<p align="center"><b>轻快、不卡顿的 Windows 文件管理器。</b><br>
基于 Rust 与 GPU 渲染，内置 Everything 级全盘秒搜。</p>

<p align="center">
  <a href="https://github.com/jjoji9600-lang/LiteExplorer/releases"><img src="https://img.shields.io/github/v/release/jjoji9600-lang/LiteExplorer?label=release&color=2563eb" alt="最新版本"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-2563eb" alt="Windows 10 和 11">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-2563eb" alt="AGPL-3.0"></a>
</p>

<p align="center"><a href="README.md">English</a> · <b>简体中文</b> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.ru.md">Русский</a> · <a href="README.fr.md">Français</a> · <a href="README.ko.md">한국어</a></p>

---

## 下载

| | x64（绝大多数电脑） | ARM64 |
| --- | --- | --- |
| **安装版（推荐）** | [liteexplorer-setup.exe](https://github.com/jjoji9600-lang/LiteExplorer/releases/latest/download/liteexplorer-setup.exe) | [liteexplorer-arm64-setup.exe](https://github.com/jjoji9600-lang/LiteExplorer/releases/latest/download/liteexplorer-arm64-setup.exe) |
| **绿色便携版** | [liteexplorer.exe](https://github.com/jjoji9600-lang/LiteExplorer/releases/latest/download/liteexplorer.exe) | [liteexplorer-arm64.exe](https://github.com/jjoji9600-lang/LiteExplorer/releases/latest/download/liteexplorer-arm64.exe) |

支持 Windows 10（1809 及以上）与 Windows 11。[查看全部版本 →](https://github.com/jjoji9600-lang/LiteExplorer/releases)

## 为什么选择 LiteExplorer

- **怎么用都不卡**：十万文件大目录、离线网络盘、大批量复制都在后台跑，界面始终丝滑。
- **自带全盘秒搜（`Ctrl+E`）**：输入即出结果，支持路径/正则/排除筛选、按相关性/时间/大小排序、`Ctrl+Space` 预览、直接拖出文件，也能设全局热键随时呼出。
- **一键替代 Windows 文件资源管理器**：打开 **设置 › 集成 › 一键替代 Windows 文件资源管理器**，点一下就接管打开文件夹、`Win+E`、后台常驻、开机自启与开始菜单快捷方式，完全不用碰注册表；想换回来点 **一键还原** 即可。
- **顺手又高效**：多标签与工作区、双窗格同步浏览与对比、空格快速预览、轻量右键菜单、批量重命名、撤销/重做、跨目录暂存架。
- **干净无打扰**：无广告、无账号、无遥测，自动更新带独立签名校验。

## 一键替代 Windows 文件资源管理器

1. 打开 LiteExplorer，进入 **设置 › 集成**。
2. 点击 **一键替代**。
3. 随时想切回系统自带资源管理器？点击 **一键还原**，原有设置会自动恢复。

## 常见问题

<details>
<summary><b>第一次运行时 Windows 提示 SmartScreen 或安全警告怎么办？</b></summary>

当前构建尚未使用商业代码签名证书，首次运行可能出现 SmartScreen 提示。只要是从本仓库 Releases 页面下载的，点击 **更多信息 › 仍要运行** 即可。每个版本都附有 SHA-256 校验值。

</details>

<details>
<summary><b>怎么卸载？</b></summary>

安装版直接到 Windows **设置 › 应用** 中卸载即可。便携版可在 **设置 › 关于与更新 › 从这台电脑卸载 LiteExplorer** 一键清理，并自动把文件夹打开方式交回系统资源管理器。

</details>

<details>
<summary><b>会不会修改系统核心文件？</b></summary>

不会。绝不会碰 `C:\Windows\explorer.exe`。文件夹接管与 `Win+E` 仅作用于当前用户并自动备份，随时可无痕还原。

</details>

## 从源码编译

需要 Windows 10/11、MSVC 生成工具与 Rust：

```powershell
pwsh -NoProfile -File scripts/build-liteexplorer.ps1 -Profile release-fast
pwsh -NoProfile -File scripts/install-liteexplorer.ps1 -Profile release-fast
```

如需在安装时同步开启一键替代资源管理器，可在第二条命令末尾加上 `-EnableTakeover`。

## 开源协议

LiteExplorer 基于 [AGPL-3.0](LICENSE) 开源协议发布。修改自 Arke（Copyright © 2026 Koimsurai），详情见 [NOTICE](NOTICE) 与 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。
