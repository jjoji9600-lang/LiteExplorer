# LiteExplorer 加固与体验提升技术规格说明书（Spec）

> 文档状态：执行中  
> 创建日期：2026-12-26  
> 基线版本：Arke 0.15.0 二开分支（HEAD `0a0ef0e7` + 前序 6 项修复工作树）  
> 核心原则：**Spec 先行 → 测试先行（RED → GREEN）→ 最小精准改动 → 零回归全绿验收**

---

## 1. 背景与目标

LiteExplorer 基于 Arke 0.15.0 进行二次开发，核心定位是“用一款软件同时替代文件资源管理器与 Everything，并且永不卡顿”。在前序 6 项修复完成之后，通过全面源码核查与测试基线检查，发现仍存在以下问题与体验短板：

1. **文件夹接管与共存冲突**：`folder_handler` 只识别 `arke.exe` 而不识别 `liteexplorer.exe`，且 COM CLSID 仍沿用上游 Arke GUID，导致接管/卸载无法干净还原、与原版 Arke 共存时会互相覆盖注册表。
2. **自动更新误覆盖风险与发布链路断层**：`release.toml` 仍指向 `Koimsurai/Arke`，`update.rs` 仍匹配上游资产，`xtask` 仍构建不存在的 `--bin arke`，`installer/arke.iss` 仍残留旧 CLSID/AUMID/exe 名；此外 `NOTICE` 与设置 › 关于 页缺少 AGPL-3.0 §5 要求的显著修改声明与日期。
3. **既有测试与源码守卫未全绿**：6 个新增评估集成测试缺少 3 行 SPDX 文件头；`arke-platform::windows::app_id` 单元测试仍断言旧 `"Koimsurai.Arke"`；`source_checks` 中 `controls_come_from_the_components` 与 `locale_texts_dont_spell_out_keys_the_user_can_change` 存在红灯。
4. **Everything 浮层正确性与响应性缺陷**：H-01（`GlobalSearch` 实体存在但 `enabled == false` 时误报正在准备/建立）、H-02（相似命中与精确命中混排无分组）、UI 线程同步调用 `path.is_dir()`、`regex_mode` 破坏其他过滤器 token、每次按键新建 OS 线程、单文件 1230 行过于庞大。
5. **核心检索引擎热路径冗余分配**：`Query::accepts` 热循环内反复调用 `Wildcard::new` 与多次 `name.to_lowercase()`；`Index::scan` 对同目录下每个文件重复对父路径执行归一化。
6. **体验跃升机会**：改用 `uniform_list` 虚拟滚动与预计算行模型、支持相关性/最新修改/最大文件排序切换（`BestBy`）、打通 `Ctrl+Space` 与行内按钮触发 Quick Look 预览、支持结果行原生文件拖出（复用 `DraggedFiles::from_shelf`）、新增独立全局热键随时呼出 Everything 浮层。
7. **工程治理与仓库卫生**：`.gitignore` 未忽略过程目录 `.agent-teams/` 与 `reports/`；`AGENTS.md` 仍是空白占位模板；`scripts/build-liteexplorer.ps1` 硬编码 VS2022 路径与 `1.100.0` 工具链版本。

---

## 2. 需求编号与规格契约

### SP-1：`folder_handler` 可执行文件识别与独立 COM CLSID 共存隔离

- **文件范围**：`crates/core/src/folder_handler.rs`、`crates/core/src/folder_handler/machine.rs`、`crates/app/src/platform/windows/folder_com.rs`、`crates/app/src/platform/windows/folder_handler.rs`、`crates/app/src/platform/windows/machine_class.rs`、`installer/arke.iss`。
- **规格契约**：
  1. 将 `ARKE_CLSID` 更换为 LiteExplorer 独立 RFC 4122 v4 GUID：`"{4D9C2E71-8A3F-4B6D-9E12-7C4B5A90F318}"`，严禁与上游 `"{8F3B6C21-4E7A-4D2B-9C5E-A1D04F7E3340}"` 相同。
  2. 同步 `folder_com.rs` 的 `CLSID`、`machine.rs` 的 `MARK`（`"Open folders in LiteExplorer"`）与 `NAME`（`"LiteExplorer"`）以及 `installer/arke.iss` 的 CLSID/AppID/AUMID（`"LiteExplorer.App"`）与 `liteexplorer.exe` 引用。
  3. 扩展 `is_arke_exe(name: &str)` 同时识别：
     - `liteexplorer.exe` 与 `liteexplorer-*.exe`（排除 `liteexplorer-indexd.exe`）；
     - 遗留 `arke.exe` 与 `arke-*.exe`（排除 `arke-indexd.exe`）。
  4. `liteexplorer.exe` 与 `liteexplorer-0.15.0.exe` 执行 `apply` → `restore` 必须完全清空注册表且 `left_alone == 0`。

### SP-2：上游自动更新防误覆盖隔离、`xtask` 同步与 AGPL-3.0 §5/§7 合规

- **文件范围**：`release.toml`、`crates/app/src/update.rs`、`crates/app/src/update_quiet.rs`、`NOTICE`、`crates/app/src/build_info.rs`、`crates/app/src/workspace/settings_panel/about.rs`、`tools/xtask/src/main.rs`。
- **规格契约**：
  1. `release.toml` 将 `repo` 置空为 `""`，并注明在配置独立仓库与签名密钥前禁用自动更新，绝不把用户覆盖回原版 Arke。
  2. `update.rs` 新增 `is_blocked_upstream_repo(repo: &str) -> bool` 与 `effective_releases_repo(repo: &str) -> &str`：当命中 `Koimsurai/Arke`（不区分大小写）时强制返回 `""`。`update.rs` 与 `update_quiet.rs` 中读取 `build_info::RELEASES_REPO` 的位置统一改用 `effective_releases_repo`。
  3. `NOTICE` 保留全部上游版权与 Section 7 文本不变，末尾追加显著的 AGPL-3.0 §5 修改声明（标明 LiteExplorer 基于 Arke 修改、日期 `2026-12-26`、非 Koimsurai 官方制作或支持）。
  4. `build_info.rs` 新增 `MODIFICATION_NOTICE = "LiteExplorer (modified from Arke, 2026-12-26)."`，并在 `about_legal()` 中紧接 `COPYRIGHT` 渲染。保留 `about-star` 与 `SOURCE_URL` 以维持既有测试兼容。
  5. `tools/xtask/src/main.rs` 引入 `const APP_BIN: &str = "liteexplorer";`，更新 `cmd_build` 构建目标与复制产物名称为 `liteexplorer` / `liteexplorer.exe`。

### SP-3：全工作区既有单测、SPDX 文件头与 17 项 `source_checks` 清零修复

- **文件范围**：`crates/core/tests/eval_*.rs`（6 个文件）、`crates/platform/src/windows/app_id.rs`、`crates/app/src/tests/source_checks.rs`。
- **规格契约**：
  1. 6 个 `crates/core/tests/eval_*.rs` 文件补齐完整的 3 行 SPDX 文件头，使 `xtask::headers::tests::every_source_file_has_the_header` 通过。
  2. `crates/platform/src/windows/app_id.rs` 过期断言同步为 `INSTALLED`（`"LiteExplorer.App"`）与 `"LiteExplorer.App."` 前缀，并更新文件注释说明。
  3. `source_checks::locale_texts_dont_spell_out_keys_the_user_can_change` 在 `KEY_IN_TEXT_ALLOWED` 中为 `"everything.shortcuts"` 增加清晰理由的豁免；`controls_come_from_the_components` 通过 SP-6 将 `render_chips` 重构为 `arke_ui::components::Segmented` 与 `components::Button` 自然修复，**不写入 `STAYS_LOCAL`**。

### SP-4：Everything 浮层正确性与响应性加固

- **文件范围**：`crates/app/src/everything_search.rs`、`crates/app/src/everything_search/rows.rs`、`crates/app/src/everything_search/tests.rs`、`crates/app/src/global_search.rs`、`crates/app/src/workspace/palette_overlay.rs`、`crates/app/locales/workspace.yml`。
- **规格契约**：
  1. **模块拆分**（遵循 `mod_module_files = "deny"`，严禁 `mod.rs`）：主视图 `everything_search.rs`、预计算行模型与渲染 `everything_search/rows.rs`、单元测试 `everything_search/tests.rs`。
  2. **H-01 修复与一键开启索引**：统一通过 `index_state(cx)` 判断 `GlobalSearch` 是否存在且 `enabled()` 为 `true`。关闭态绝不显示“正在准备/正在建立”，而是显示 disabled 文案并提供主按钮 `everything.enable_index` 直接调用 `GlobalSearch::enable(cx)`。
  3. **H-02 精确/相似分组**：同时存在精确与相似命中时插入 `DisplayRow::SimilarDivider` 分割行，键盘上下/翻页导航自动跳过分割行；仅有一类结果时不显示多余分割行。
  4. **消除 UI 线程同步 I/O**：`EverythingSearchEvent::OpenInSplit(PathBuf, bool)` 透传 `hit.is_dir`，`palette_overlay.rs` 移除同步 `path.is_dir()`。
  5. **修复 `regex_mode` 组合逻辑**：实现 `compose_query(raw, filter_kind, regex_mode)`，保留所有已有过滤器 token（`ext:`、`path:`、`!path:`、`size:`、`dm:`、`type:`、`file:`、`folder:`、`content:`、`tag:`、`*.x`、`!...` 等）在外，仅将剩余普通名称词包裹为 `regex:`；`file:` / `folder:` 去重采用大小写不敏感的完整 token 匹配。
  6. **常驻后台搜索线程**：在 `GlobalSearch` 实例内持有常驻搜索工作线程通道 `search_tx`（不新增全局 `static`），通过 `cancel: Arc<AtomicBool>` 跳过已取消的积压任务，消除高频敲字创建/销毁 OS 线程抖动，**严禁在 `run_query` 中使用 `timer()` 防抖以免阻塞 `TestAppContext` 假时钟**。

### SP-5：核心检索引擎热路径零冗余分配优化

- **文件范围**：`crates/core/src/index_query.rs`、`crates/core/src/index/search.rs`。
- **规格契约**：
  1. 保留 `pub or_groups: Vec<Vec<String>>` 公开字段契约不变；新增私有 `or_compiled: Vec<Vec<OrBranch>>` 在 `apply_or_group` 解析期一次性编译通配符，消除 `accepts` 热循环内的 `Wildcard::new`。
  2. `Query::accepts` 对 `name` 惰性计算单次 `to_lowercase()` 并复用。
  3. 新增 `normalize_path_buf(raw: &str) -> String` 与 `accepts_normalized_path(&self, normalized_dir: &str, name: &str, scratch: &mut String) -> bool`，在 `Index::scan` 的 `Work` 中复用 `path_buf` 与已归一化父路径缓存，避免每文件堆分配。

### SP-6：Everything 浮层高杠杆体验升级

- **文件范围**：`crates/app/src/everything_search.rs`、`crates/app/src/everything_search/rows.rs`、`crates/app/src/explorer.rs`、`crates/app/src/explorer/preview.rs`、`crates/app/src/global_hotkey.rs`、`crates/app/src/commands.rs`、`crates/app/src/open_request.rs`、`crates/app/src/lib.rs`、`crates/app/src/workspace/palette_overlay.rs`、`crates/app/locales/workspace.yml`（及 `cmd.global_search` 所在 locale 文件）。
- **规格契约**：
  1. **`uniform_list` 虚拟滚动 + 预计算展示模型**：查询回调构建 `Vec<DisplayRow>`（缓存 `name`/`parent`/`size_text`/`date_text`/`kind`），所有行等高 `theme::scaled_px(44.)`，渲染路径零全量重建。
  2. **工具栏组件化与排序切换**：使用 `arke_ui::components::Segmented` + `components::segment` 绘制类型筛选（全部/文件/文件夹）与排序切换（相关性 `BestBy::Match` / 最新修改 `BestBy::Newest` / 最大文件 `BestBy::Largest`），使用 `components::Button` 绘制正则开关与“在标签页查看全部”。非 `BestBy::Match` 排序时传 `similar = false`。
  3. **Quick Look 预览联动**：绑定 `ctrl-space`（`EverythingQuickLook`）并在行右侧提供 `IconButton` 预览按钮，发射 `EverythingSearchEvent::QuickLook(IndexHit)`；`Explorer` 新增 `quick_look_override: Option<(PathBuf, Entry)>` 与 `open_quick_look_for_hit(hit, cx)`，零同步磁盘 I/O 立即打开快速预览，在关闭/移动光标/导航时自动清空覆盖。
  4. **原生文件拖出**：`Workspace::open_everything_search` 传入 `active_view.downgrade()`，结果行附加 `DraggedFiles::from_shelf` + `DragPreview::start`，支持直接拖入窗格/侧边栏/外部应用。
  5. **独立全局热键**：新增 `EVERYTHING_COMMAND_ID = "global_everything_search"`，将 `global_hotkey::State` 泛化为 `BTreeMap<&'static str, Entry>`（不新增额外 `Global` 类型），提供 `follow_many`，并在 `commands.rs`、`open_request.rs`、`lib.rs` 接入任意程序呼出 Everything 浮层能力。
  6. **17 语言完整本地化**：新增 `everything.enable_index`、`everything.similar_heading`、`everything.sort.match`、`everything.sort.newest`、`everything.sort.largest`、`everything.quick_look`、`cmd.global_everything_search` 共 7 个 key，覆盖全部 17 种语言；保留 `everything.shortcuts` 原文不动。

### SP-7：工程治理与仓库卫生

- **文件范围**：`.gitignore`、`AGENTS.md`、`scripts/build-liteexplorer.ps1`。
- **规格契约**：
  1. `.gitignore` 追加 `.agent-teams/` 与 `reports/`，**不删除磁盘上已有文件**。
  2. `AGENTS.md` 重写为贴合 LiteExplorer 真实 14-crate workspace 结构的维护规范。
  3. `scripts/build-liteexplorer.ps1` 优先使用 `vswhere.exe` 自动探测 MSVC（兼容各版本 VS），并从 `rust-toolchain.toml` 读取工具链版本。

---

## 3. 明确不做与红线

- 不删除用户现有 `reports/`、`.agent-teams/` 或其他既有文件。
- 不删除、注释或弱化既有测试断言（仅修正明确与 LiteExplorer 既定改名决策冲突的过期断言，如 `app_id.rs` 的 `"Koimsurai.Arke"`）。
- 不向 `Cargo.toml` 引入新的第三方 crate。
- 不在业务代码中新增 `unwrap()`、`expect()`、`panic!()`、`todo!()`、`unimplemented!()` 或 `println!`。
- 不伪造尚未部署的发布仓库 URL，不主动执行 `git push` 或提交原有未提交变更。
- 严格遵守 `source_checks.rs` 全部 17 项守卫与 3 行 SPDX 文件头约束。

---

## 4. TDD 测试矩阵与验收口径

| 编号 | 先行红灯测试 | 预期失败原因（RED） | 验收目标（GREEN） |
| --- | --- | --- | --- |
| SP-3 | `xtask::headers::tests::every_source_file_has_the_header`、`arke-platform::windows::app_id::tests`、`source_checks` | 缺 SPDX 头、旧 AUMID 断言、未豁免快捷键文案与未组件化芯片 | 对应测试全部通过 |
| SP-1 | `liteexplorer_file_names_count_as_own_exe`、`liteexplorer_release_exe_is_undone_completely`、`clsid_is_distinct_from_upstream_arke` | `is_arke_exe` 不识别 `liteexplorer*`、CLSID 仍为上游 GUID | `folder_handler` 与 `folder_com` 全绿 |
| SP-2 | `upstream_arke_repo_is_blocked_for_updates`、`notice_and_build_info_carry_liteexplorer_modification_notice`、`release_toml_does_not_point_to_upstream_arke`、`workspace_app_bin_is_liteexplorer` | 函数/常量未实现、`release.toml` 仍指向上游、`xtask` 仍写 `arke` | `update::`、`build_info`、`xtask` 全绿 |
| SP-5 | `or_group_wildcard_and_substr_precompiled_semantics`、`accepts_normalized_path_matches_accepts_path_equivalence` | 新方法尚未实现 | `arke-core` 全目标与 6 个 `eval_*.rs` 全绿 |
| SP-4 | `compose_query_preserves_filters_in_regex_mode`、`display_rows_separate_exact_and_similar_and_skip_divider_navigation`、`eval_fix_overlay_h01_disabled_entity_shows_disabled_and_enable_button` | 旧 `effective_query` 错包过滤器、无分组分割、H-01 误显示 preparing | `everything_search` 与 `eval_fix_render` 全绿 |
| SP-6 | `new_overlay_locale_keys_exist_in_all_17_languages`、`eval_fix_overlay_h02_similar_divider_and_sort_switch_render`、`eval_fix_overlay_quick_look_opens_from_hit`、`global_everything_search_registers_and_fires_independently` | key 缺失、无排序与分割、无 Quick Look 联动、仅支持单一全局热键 | `source_checks` 17/17、`global_hotkey`、`tests_commands`、`eval_fix_render` 全绿 |
| SP-7 | `scripts/build-liteexplorer.ps1 -Profile release-fast`、`git status` 检查 | 硬编码路径与工具链、未忽略过程目录 | 产物生成且设置 Medium 完整性级别 |

### 最终一键验收命令

1. `cargo fmt --all -- --check`
2. `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings`
3. `cargo test -p arke-core --all-targets --features test-support --offline`
4. `cargo test -p arke-platform --lib --offline windows::app_id::tests`
5. `cargo test -p xtask --offline`
6. `cargo test -p arke-app --lib --offline tests::source_checks`
7. `cargo test -p arke-app --lib --offline everything_search`、`tests::eval_fix_render`、`global_hotkey`、`build_info`、`tests::tests_commands`、`tests::whats_new::the_about_star_button_only_opens_github`、`platform::windows::folder`
8. `pwsh -NoProfile -File scripts/build-liteexplorer.ps1 -Profile release-fast`
9. `pwsh -NoProfile -File reports/fix/tests/run_fix_guards.ps1`（若存在）

---

## 5. 独立发展战略与发布脱钩切换清单（Phase 2）

已确认 **LiteExplorer 走独立演进分叉路线**：不再以与上游 `Koimsurai/Arke` 保持可合并性为约束，后续 UI、文档、多语言与核心特性按 LiteExplorer 自身路线图演进。

### 5.1 必须永久保留的 AGPL-3.0 §5/§7 合规底线

- 源码、安装包与 `Settings › About` 中保留 `Copyright (C) 2026 Koimsurai` 与原始 `LICENSE`。
- `NOTICE` 与 `Settings › About` 保留 LiteExplorer 基于 Arke 修改的显著声明及修改日期（`2026-12-26`）。
- 绝不暗示 LiteExplorer 是 Koimsurai 官方发布或由其支持，且绝不从上游 Arke 自动更新覆盖。

### 5.2 自有仓库与签名密钥就绪后的一键脱钩清单（6 项）

| 序号 | 切换项 | 位置 | 目标状态 | 当前状态 |
| --- | --- | --- | --- | --- |
| 1 | 发布仓库配置 | `release.toml` | 填入 LiteExplorer 自有 GitHub `owner/name` | 待提供仓库名（已备 `scripts/set-release-repo.ps1`，当前安全置空 `""`） |
| 2 | 源码与关于页链接 | `crates/app/src/build_info.rs` | 更新 `SOURCE_URL`，移除或重定向原版 `Star on GitHub` 入口 | 待提供仓库名（`scripts/set-release-repo.ps1` 会同步更新 `SOURCE_URL`） |
| 3 | 自动更新签名公钥 | `crates/app/src/update_sig.rs`、`tools/xtask/src/main.rs`、`scripts/setup-signing-key.ps1` | 移除上游公钥，提供独立 `minisign` 密钥生成与写入工具 | 已完成并验证（上游公钥已移除，`cargo xtask keygen` 与 `setup-signing-key.ps1` 就绪） |
| 4 | 更新资产前缀与构建命名 | `crates/app/src/update.rs`、`crates/app/src/whats_new.rs`、`tools/xtask/src/main.rs`、`packaging/linux/bundle.sh` | 将 `arke-<version>*` 资产前缀统一切换为 `liteexplorer-<version>*` | 已完成并验证（`exe`/`pdb`/`setup`/`notes`/`changelog`/`linux` 全链路统一） |
| 5 | 后台索引服务隔离 | `crates/indexd/`、`crates/app/src/uninstall.rs` | 将服务名从 `ArkeIndex` 独立为 `LiteExplorerIndex`，隔离管道/安装目录/systemd 单元 | 已完成并验证（Windows/Linux 服务标识与卸载器 `SETUP_UNINSTALL_KEY` 已同步） |
| 6 | 文档/截图/安装器外链 | `README*.md`、`installer/arke.iss` | 将上游下载表、支持链接与截图全部切换至 LiteExplorer 自有渠道 | 待提供仓库名（`scripts/set-release-repo.ps1` 会同步更新 `installer/arke.iss` URL） |

### 5.3 Phase 2 子规格契约（P2-A ～ P2-C）

#### P2-A：独立 `minisign` 签名工具链与上游公钥移除
- **范围**：`crates/app/src/update_sig.rs`、`tools/xtask/src/main.rs`、`scripts/setup-signing-key.ps1`、`scripts/set-release-repo.ps1`。
- **契约**：
  1. 移除 `update_sig.rs` 中的上游 Koimsurai 公钥，`KEYS` 置为 `const KEYS: [&str; 0] = [];`，避免上游发行包误通过签名校验；源码中不留存裸上游公钥字面量。
  2. `xtask` 新增精确解析 `const KEYS:` 数组块的 `parse_update_keys`，当未配置公钥时明确拦截发布/签验并提示运行 `cargo xtask keygen`。
  3. 复用 `tools/xtask` 已有的 `minisign` 依赖（零新增 crate）实现 `cargo xtask keygen --out <DIR> [--apply] [--force]`：强制校验输出目录位于仓库外部（防私钥误入仓），生成 `.key`/`.pub` 并自检配对，严禁打印私钥原文。
  4. 提供 `scripts/setup-signing-key.ps1` 与 `scripts/set-release-repo.ps1`（严格校验 `owner/repo` 格式并拒绝 `Koimsurai/Arke`）。

#### P2-B：后台索引服务与卸载器彻底隔离
- **范围**：`crates/indexd/src/{proto,install,client,cli,linux}.rs`、`crates/indexd/src/linux/{install,client,cli}.rs`、`crates/app/src/uninstall.rs`。
- **契约**：
  1. Windows 服务名改为 `LiteExplorerIndex`，命名管道改为 `\\.\pipe\liteexplorer-indexd`，安装路径改为 `%ProgramFiles%\LiteExplorer\liteexplorer-indexd.exe`，显示名与描述切换为 LiteExplorer。
  2. Linux 单元与目录隔离为 `liteexplorer-indexd.service`、`/usr/local/sbin/liteexplorer-indexd`、`/var/lib/liteexplorer-indexd`、`/run/liteexplorer-indexd`，移除上游 Documentation / NixOS 链接。
  3. `dev_pipe()` 与 Linux socket 环境变量优先读取 `LITEEXPLORER_INDEXD_PIPE` / `LITEEXPLORER_INDEXD_SOCKET`，仅在 `debug_assertions` 下兼容回退旧环境变量。
  4. `uninstall.rs` 的 `SETUP_UNINSTALL_KEY` 同步为 `installer/arke.iss` 的独立 AppId；`other_copies()` 同时识别 `liteexplorer.exe` 与遗留 `arke.exe`；`is_own_running_exe` 排除 `liteexplorer-indexd` 与 `arke-indexd`。暂不迁移 `%APPDATA%\Arke` / `%LOCALAPPDATA%\Arke` 数据目录。

#### P2-C：发布资产前缀统一（`arke-*` → `liteexplorer-*`）
- **范围**：`crates/app/src/update.rs`、`crates/app/src/whats_new.rs`、`tools/xtask/src/main.rs`、`packaging/linux/bundle.sh`、`installer/arke.iss`、`crates/app/src/tests/{quiet_update,whats_new}.rs`。
- **契约**：
  1. `update.rs`、`whats_new.rs`、`xtask` 与 `packaging/linux/bundle.sh` 统一以 `liteexplorer-` 为资产前缀（`exe`、`pdb`、`setup.exe`、`notes.md`、`changelog.<lang>.md`、`linux-<arch>.*` 及固定名 `latest_names`），与 `installer/arke.iss` 的 `OutputBaseFilename=liteexplorer-{#AppVersion}{#ArchSuffix}-setup` 保持一致。
  2. `whats_new::fetch_localized_changelog` 通过 `update::effective_releases_repo` 读取仓库并在为空时直接返回 `None`。
  3. `update.rs` 拒绝 `arke-*` 前缀资产，保持 `TARBALL_PROGRAM = "arke.app/bin/arke"` 与 `TARBALL_VIDEO_HOST = "arke.app/bin/arke-video-host"`（对应 `bundle.sh` 内部目录）不变。
  4. 保留 `installer/arke.iss` `AfterFailure` 中的 `\arke\updates\` 与 `{localappdata}\Arke`（因运行期数据目录暂未迁移）。

### 5.4 Phase 2 TDD 测试矩阵

| 子项 | 新增/更新测试 | 预期红灯（RED） | 验收目标（GREEN） |
| --- | --- | --- | --- |
| P2-A | `built_in_keys_exclude_upstream_arke_key`、`empty_keys_reject_any_signature`、`finds_the_update_key_built_into_arke`、`keygen_generates_valid_pair_outside_repo_and_rejects_inside_repo`、`apply_public_key_replaces_empty_and_existing_key_arrays` | 旧上游公钥仍在、无 `keygen` / `parse_update_keys` | `update_sig::tests` 与 `xtask` 密钥测试全绿 |
| P2-B | `service_identity_is_isolated_from_upstream_arke`、`installs_under_program_files`、`recognizes_liteexplorer_and_excludes_indexd_processes` | 仍为 `ArkeIndex` / `arke-indexd` / 无纯函数识别 | `arke-indexd` 与 `uninstall::tests` 全绿 |
| P2-C | `rejects_upstream_arke_prefixed_assets`、`setup_name_matches_inno_output_base_filename`、更新 `whats_new`/`xtask`/`quiet_update` 断言 | 仍接受/生成 `arke-*` 资产 | `update::tests`、`whats_new`、`quiet_update`、`xtask` 全绿 |

