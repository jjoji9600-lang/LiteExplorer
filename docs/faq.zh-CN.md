# 常见问题与已知限制

[English](faq.md)

大家反复问到的问题。每条都写了会发生什么、为什么、怎么办。这里没有的，使用问题请到
[Discussions](https://github.com/Koimsurai/Arke/discussions)，设置 › 关于与更新 › 反馈问题 会开好一份附上版本和日志的问题回报。

LiteExplorer 是基于上游 Arke 项目的修改版。它自己的发布与更新渠道尚未切换：当前 [README](../README.zh-CN.md#下载)
里的下载链接仍指向上游 Arke 的发布资源，不是 LiteExplorer 已发布的下载。

## 打开文件夹与 Win+E

### Win+E 或任务栏的文件资源管理器图标还是打开文件资源管理器

有些电脑上，Windows 会把 Win+E 和任务栏的文件资源管理器图标直接交给文件资源管理器，不经过 LiteExplorer 接管时用的设置
（Windows 从 2026 年底开始陆续推送的改动）。这种电脑上 LiteExplorer 仍然能接住 Win+E，但只在它运行时：请保持
**设置 › 常规 › 关闭窗口后继续在后台运行** 打开。从通知区域退出 LiteExplorer 后，Win+E 会再打开文件资源管理器，这在这些电脑上是正常的。

任务栏图标 LiteExplorer 不处理：请把文件资源管理器从任务栏取消固定，改固定 LiteExplorer。详细说明：
[LiteExplorer 对系统做的更改](system-changes.md#open-folders-in-liteexplorer)（英文）。

### 在桌面双击文件夹，会闪一下文件资源管理器窗口

桌面本身是文件资源管理器的一部分，有些电脑上它会自己打开文件夹，不询问该用哪个程序。LiteExplorer 看到新的文件资源管理器窗口后，
会打开那个文件夹并关掉该窗口，所以会短暂出现一下。从其他程序、快捷方式和 Win+E 打开的文件夹会直接进 LiteExplorer。
在 [#1862](https://github.com/Koimsurai/Arke/issues/1862) 追踪。

### 文件资源管理器开着窗口时，有些文件夹仍在文件资源管理器里打开

QTTabBar 这类文件资源管理器的标签页插件，会把每个新开的文件资源管理器窗口并进已打开窗口的标签页里。LiteExplorer 看不到新窗口，
也就接不走那个文件夹，所以它留在文件资源管理器里。没有开着文件资源管理器窗口时，或卸载插件后，文件夹会在 LiteExplorer 里打开
（[#1974](https://github.com/Koimsurai/Arke/issues/1974)）。

这两个功能互相冲突，请只用其中一个：关掉插件里“新窗口以标签页打开”的选项（或卸载插件），
或者关掉“用 LiteExplorer 打开文件夹”，继续用插件。

### “此电脑”或 Win+E 打开的是用户文件夹，不是磁盘

两者都打开 **设置 › 标签页与窗口 › 新窗口打开位置** 指定的位置。选“主页”就能看到磁盘和收藏。

### 其他程序的打开／保存对话框还是 Windows 自己的

要替换它们得把代码放进每个其他程序里，LiteExplorer 默认不这么做。原因和目前进度：
[Discussion #1288](https://github.com/Koimsurai/Arke/discussions/1288)。

## 右键菜单

### 其他程序加到右键菜单的项目反应慢，或显示超时

LiteExplorer 在另一个进程里读取其他程序的菜单项，这样慢或坏掉的扩展不会让 LiteExplorer 卡住或崩溃。菜单打开时会先显示这类项目上次读到的内容，
扩展一回应就能用。会先查资料的扩展，例如版本控制（TortoiseSVN）或网盘，可能要几秒。如果某个菜单一直超时，请用“反馈问题”回报。

## 搜索与视图

### 怎样打开极速全盘搜索？

按 `Ctrl+E`，或点折叠侧栏顶部的放大镜快捷搜索按钮，或在命令面板（`Ctrl+Shift+P`）里运行“极速全盘搜索 (Everything)”。
浮层最多显示 100 条命中，按 `Tab` 可在当前标签页查看全部结果。标签页搜索框里的“搜索此电脑”仍是 `Ctrl+K`。
两者都用 LiteExplorer 自己的索引，不连接独立的 Voidtools Everything 程序。完整说明见[搜索语法](search.md)（英文）。

### 怎样排除 tmp 文件夹及其里面的全部内容？

用 `!path:`，不要只用 `!word`。`path:downloads !path:tmp` 会保留 downloads 下的项目，但排除 tmp 文件夹及其内容，
因为它检查每个项目的完整路径；`path:downloads !tmp` 只排除名称本身含 `tmp` 的项目，`downloads\tmp\report.pdf` 仍会出现。
完整规则见 [`!word` 与 `!path:`](search.md#word-and-path)（英文）和[搜索语法](search.md)。

### 搜索结果只能用列表显示

子文件夹和整台电脑的搜索结果目前用详细信息视图。搜索结果的图标和照片视图在
[#1211](https://github.com/Koimsurai/Arke/issues/1211) 追踪。

### 全电脑搜索找不到 LiteExplorer 关闭期间改动的文件

没开搜索服务时，LiteExplorer 在运行期间靠监看文件夹保持索引最新，所以关闭期间的改动可能缺少。打开
**设置 › 搜索 › 实时更新（后台服务）**：服务会读取每个 NTFS 磁盘的更改日志，LiteExplorer 一启动索引就是最新的。
详细说明：[NTFS 更改日志](change-journal.md)（英文）。

## 设备与网络

### 手机或相机放不进文件

LiteExplorer 能像文件资源管理器一样把文件复制到手机和电子书阅读器，但有些设备通过 USB 只能读：iPhone、大部分相机和锁定的存储卡。
这类设备做不到的操作，LiteExplorer 不会提供。Android 手机插上后，在 USB 通知里选**文件传输**；手机没解锁时只会显示部分文件夹，或一个都没有。

## 安装与更新

### Linux 上升级后，设置 › 关于 还是显示旧版本

LiteExplorer 关掉窗口后会继续在后台运行，所以旧版本会留在内存里直到它退出。运行 `liteexplorer --quit` 再重新打开 LiteExplorer。

### LiteExplorer 打不开时日志在哪里？

Windows 是 `%LOCALAPPDATA%\LiteExplorer\arke.log`，Linux 是 `~/.local/state/liteexplorer/arke.log`。
日志文件名 `arke.log` 为兼容而保留。请把它附在问题回报里。

### 这个下载是真正的 LiteExplorer 发布版吗？

LiteExplorer 自己的发布渠道尚未切换。当前 README 下载表里的链接指向**上游 Arke** 的发布资源，是真实的上游 Arke 下载，
不是 LiteExplorer 已发布的安装包。上游 Arke 的官方下载渠道见 [安全说明 › 官方下载](../SECURITY.md#official-downloads)（英文）；
其他地方的副本曾被发现夹带恶意软件。README 下载表旁也写有发布状态说明。
