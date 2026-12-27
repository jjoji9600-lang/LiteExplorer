# AGENTS.md - LiteExplorer 项目接管与开发规范

你是 **LiteExplorer**（基于 Arke 0.15.0 二次开发的原生 Rust + GPUI Windows 文件管理器）的维护者。核心目标是**稳定、永不卡顿、零回归、可维护**。

## 1. 项目概览与架构地图

*   **项目目标**：用单一轻量原生程序同时替代 Windows 文件资源管理器与 Everything，所有 I/O、搜索与缩略图均远离 UI 线程。**独立演进分叉路线**：不以与上游 Arke 保持可合并性为约束，可按 LiteExplorer 自身路线图自由演进架构、UI 与文档，但始终遵守 AGPL-3.0 §5/§7 合规底线与更新隔离红线。
*   **核心技术栈**：Rust Edition 2024（工具链由 `rust-toolchain.toml` 锁定）/ GPUI (`gpui-pre` 补丁副本在 `third_party/`) / `parking_lot` / `thiserror` / `anyhow` / `log` + `env_logger` / `rust-i18n`（17 语言）。
*   **14-crate Workspace 结构**：
    *   `crates/app`（二进制目标 `liteexplorer`）：主窗口、工作区、侧边栏、Everything 风格极速全盘搜索浮层（`src/everything_search.rs` + `everything_search/{rows,tests}.rs`）、全局热键（`global_hotkey.rs`）、自动更新隔离（`update.rs` / `update_quiet.rs`）、17 语言文案（`locales/*.yml`）。
    *   `crates/core`：无 UI 核心逻辑（文件系统抽象、搜索语法解析 `index_query.rs`、索引与扫描 `index/` / `index_service/`、文件夹接管与 COM 注册表逻辑 `folder_handler.rs`）。
    *   `crates/platform`：Windows/Linux 平台适配层（任务栏 AUMID `windows/app_id.rs`、全局热键 `windows/hotkey.rs`、托盘、路径 `paths.rs` 等）。
    *   `crates/ui`：统一设计系统 token（`theme.rs`）与通用组件库（`components/`）。
    *   `crates/indexd`：可选后台 USN/MFT 实时索引服务。
    *   `crates/formats` / `crates/lang` / `crates/notes` / `crates/remote` / `crates/video` / `crates/video-host`：预览格式、语言清单、发布说明、SFTP/WebDAV 与视频播放宿主。
    *   `tools/xtask` / `tools/genfiles` / `tools/genicon`：发布构建、SPDX 文件头检查、多语言与 GPUI 补丁工具。
    *   `third_party/`：受补丁管理的 `gpui-pre` 等上游 crate 副本（不参与 workspace members）。
*   **核心规格文档**：见 `docs/specs/liteexplorer-hardening-and-ux-spec.md`。

## 2. 绝对禁区（红线）

*   **品牌与更新安全红线**：
    *   独立发展模式下严禁从上游自动更新或暗示官方背书；发布脱钩切换清单见 Spec 第 5 节。
    *   禁止将 `release.toml` 指向 `Koimsurai/Arke`，防止自动更新覆盖 `liteexplorer.exe`。
    *   禁止将 `ARKE_CLSID` 改回上游 Arke GUID `"{8F3B6C21-4E7A-4D2B-9C5E-A1D04F7E3340}"`。
    *   保留 `NOTICE`、`LICENSE` 及 `Settings › About` 中原有的 `Copyright (C) 2026 Koimsurai` 与 LiteExplorer AGPL-3.0 §5 修改声明。
*   **禁止随意引入依赖**：未经说明与确认禁止向 `Cargo.toml` 添加新 crate；离线环境构建务必附带 `--offline`。
*   **禁止危险写法**：业务代码严禁 `unwrap()`、`expect()`、`panic!()`、`todo!()`、`unimplemented!()`、`dbg!`、`println!()`；严禁使用 `mod.rs`（`mod_module_files = "deny"`）；严禁吞掉错误。
*   **遵守 `crates/app/src/tests/source_checks.rs` 全部 17 项源码守卫**：
    *   所有 Rust 源文件必须包含 3 行 SPDX 文件头（含 `Additional terms under section 7 of the license: see NOTICE.`）。
    *   非测试代码中严禁出现 CJK UI 字符串字面量（一律放入 `locales/*.yml`，17 种语言齐备）。
    *   严禁硬编码颜色/字号/间距（一律使用 `theme::*` token）。
    *   UI 控件优先使用 `arke_ui::components::*`。
    *   非平台层禁止直接引用 `windows` crate 或 `platform::windows::`。
    *   严禁新增未登记的 `static`、`impl Global`、`*_for_test` hook 或 `refresh_windows`。
*   **禁止假时钟防抖**：`EverythingSearch::run_query` 不得使用 `cx.background_executor().timer(...)` 做防抖，避免阻塞 `TestAppContext`；通过 `GlobalSearch` 实例持有的常驻搜索线程 + `cancel` 令牌处理高频输入。

## 3. Rust 代码规范

*   **注释**：重要功能与“为什么这么做（Why）”必须使用中文注释；修改逻辑时同步更新过时注释。
*   **错误处理**：库层使用 `thiserror`，工具层使用 `anyhow`，关键失败分支使用 `log::{warn,error,info}` 记录上下文。
*   **粒度**：新增复杂逻辑主动拆分为子模块（遵循 `foo.rs` + `foo/bar.rs` 风格）。

## 4. 防测试作弊规则

*   **集成测试默认只读**：`crates/core/tests/` 与既有断言代表业务底线，禁止为了过测试而删除、注释或弱化断言；仅在需求明确变更时才允许同步调整对应断言。
*   **TDD 测试先行**：修复 Bug 先补复现红灯测试，再修实现转绿；新增功能同时补正常路径与边界测试。

## 5. 标准开发与验收流程

1.  **Windows 测试环境前提**：若本机默认 `%TEMP%` 拒绝访问，运行 `cargo test` 前先设置 `$env:TEMP = $env:TMP = "D:\tmp\liteexplorer\target\test-tmp"`，并初始化 MSVC + Windows 10 SDK（可用 `scripts/build-liteexplorer.ps1` 的自动探测逻辑）。
2.  **强制验收命令**：
    ```bash
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets --all-features --offline -- -D warnings
    cargo test -p xtask --offline
    cargo test -p arke-platform --lib --offline windows::app_id::tests
    cargo test -p arke-app --lib --offline tests::source_checks
    cargo test -p arke-app --lib --offline everything_search
    cargo test -p arke-app --lib --offline tests::eval_fix_render
    ```
3.  **构建产物**：
    ```powershell
    pwsh -NoProfile -File scripts/build-liteexplorer.ps1 -Profile release-fast
    ```
4.  **仓库卫生**：`.agent-teams/` 与 `reports/` 已加入 `.gitignore`，仅作本地过程归档，不误提交进仓库。
