// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! LiteExplorer 独立 Everything 风格极速全盘搜索浮层（Ctrl+E 或全局热键呼出）。
//!
//! - 纯原生驱动：直接复用内置 `GlobalSearch`（`arke_core::index_service::IndexSet`）的常驻后台线程。
//! - 完整语法支持：`ext:`、`size:`、`dm:`、`type:`、`file:`、`folder:`、`!` 排除、
//!   `|` 或逻辑、`path:` 路径过滤、`regex:` 正则匹配。
//! - 高杠杆交互：虚拟滚动列表（`uniform_list`）、精确/相似分组、排序切换、
//!   `Ctrl+Space` 或行内按钮打开 Quick Look 预览、原生文件拖拽导出。

use std::ops::Range;
use std::path::PathBuf;
use std::time::Instant;

use arke_core::index::IndexHit;
use arke_core::index_query::{BestBy, Kind, Query};
use arke_core::index_service::IndexStatus;
use gpui::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyBinding,
    MouseButton, ScrollStrategy, Subscription, Task, UniformListScrollHandle, WeakEntity, Window,
    actions, div, prelude::*, svg, uniform_list,
};
use rust_i18n::t;

use crate::a11y::A11yExt as _;
use crate::assets::Icon;
use crate::components::{Button, ButtonSize, ButtonVariant, Segmented, segment};
use crate::explorer::Explorer;
use crate::global_search::GlobalSearch;
use crate::text_input::{InputEvent, TextInput};
use crate::theme::{self, UiFont as _};

mod rows;
#[cfg(test)]
mod tests;

use rows::{
    DisplayRow, build_display_rows, first_selectable_row, format_count, row_height,
    step_selectable_row,
};

actions!(
    everything_search,
    [
        EverythingUp,
        EverythingDown,
        EverythingPageUp,
        EverythingPageDown,
        EverythingReveal,
        EverythingSplit,
        EverythingCopyPath,
        EverythingToTab,
        EverythingQuickLook,
    ]
);

const CONTEXT: &str = "EverythingSearch";
/// 浮层展示的最大命中数（保持高密度流畅滚动；更多结果按 Tab 转入标签页查看）
const OVERLAY_LIMIT: usize = 100;
/// 翻页步长
const PAGE_STEP: usize = 10;

/// 第一条速查示例的说明：近 7 天的文档。
fn example_recent_docs() -> String {
    t!("everything.example.recent_docs").into_owned()
}

/// 第二条速查示例的说明：按竖线 OR 组合多种图片后缀。
fn example_image_or() -> String {
    t!("everything.example.image_or").into_owned()
}

/// 第四条速查示例的说明：正则匹配以 2026 开头的名称。
fn example_regex_prefix() -> String {
    t!("everything.example.regex_prefix").into_owned()
}

/// 第三条速查示例的说明：`path:downloads !path:tmp` 限定 downloads 路径，
/// 并排除 tmp 目录及其内容。排除整个目录必须用 `!path:`；旧的 `!tmp`
/// 只按名称子串排除，会把“排除 tmp 目录”表达错，不能恢复成那种写法。
fn example_downloads_without_tmp_dir() -> String {
    t!("everything.example.downloads_exclude_tmp_dir").into_owned()
}

type SyntaxExample = (&'static str, fn() -> String);

const SYNTAX_EXAMPLES: [SyntaxExample; 4] = [
    ("ext:pdf;docx dm:7d", example_recent_docs),
    ("*.png | *.jpg", example_image_or),
    (
        "path:downloads !path:tmp",
        example_downloads_without_tmp_dir,
    ),
    (r"regex:^2026.*", example_regex_prefix),
];

/// 注册 Everything 极速搜索浮层内部快捷键。
pub(crate) fn bind_keys(cx: &mut App) {
    let ctx = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("up", EverythingUp, ctx),
        KeyBinding::new("down", EverythingDown, ctx),
        KeyBinding::new("pageup", EverythingPageUp, ctx),
        KeyBinding::new("pagedown", EverythingPageDown, ctx),
        KeyBinding::new("ctrl-enter", EverythingReveal, ctx),
        KeyBinding::new("shift-enter", EverythingSplit, ctx),
        KeyBinding::new("ctrl-shift-c", EverythingCopyPath, ctx),
        KeyBinding::new("tab", EverythingToTab, ctx),
        KeyBinding::new("ctrl-space", EverythingQuickLook, ctx),
    ]);
}

/// 浮层向 `Workspace` 发出的操作事件。
#[derive(Clone, Debug)]
pub(crate) enum EverythingSearchEvent {
    /// 打开目标（文件夹开标签页，文件用系统默认程序打开）。
    Open(PathBuf, bool),
    /// 在文件夹中定位并选中目标项。
    Reveal(PathBuf),
    /// 在分屏中打开目标文件夹（附带 `is_dir`，避免 UI 线程同步访问磁盘）。
    OpenInSplit(PathBuf, bool),
    /// 在活动窗格直接对命中项打开 Quick Look 快速预览。
    QuickLook(IndexHit),
    /// 复制选中项完整路径到剪贴板。
    CopyPath(PathBuf),
    /// 将当前查询转入活动标签页的全电脑搜索视图查看全部结果。
    OpenInTab(String),
    /// 跳转至设置 › 搜索。
    OpenSearchSettings,
    /// 关闭浮层。
    Dismissed,
}

impl EventEmitter<EverythingSearchEvent> for EverythingSearch {}

/// 判断当前全盘索引是否真正处于启用状态；实体存在但设置关闭时同样返回 `None`（修复 H-01）。
fn index_state(cx: &App) -> Option<IndexStatus> {
    let global = GlobalSearch::global(cx)?;
    let g = global.read(cx);
    g.enabled().then_some(g.status)
}

/// 按双引号保留空格的方式拆分查询词。
fn tokenize_preserving_quotes(input: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let start = i;
        let mut quoted = false;
        while i < bytes.len() {
            if bytes[i] == b'"' {
                quoted = !quoted;
                i += 1;
            } else if !quoted && bytes[i].is_ascii_whitespace() {
                break;
            } else {
                i += 1;
            }
        }
        out.push(&input[start..i]);
    }
    out
}

/// 判断 token 是否属于已知过滤器/排除/通配符（正则模式下保持在 `regex:` 之外）。
fn is_filter_token(token: &str) -> bool {
    let lowered = token.to_ascii_lowercase();
    if lowered == "|" || lowered.starts_with('!') || lowered.starts_with("*.") {
        return true;
    }
    let Some((key, _)) = lowered.split_once(':') else {
        return false;
    };
    matches!(
        key,
        "ext"
            | "size"
            | "dm"
            | "datemodified"
            | "type"
            | "file"
            | "folder"
            | "path"
            | "content"
            | "tag"
            | "regex"
    )
}

/// 将原始输入、顶部类型筛选与正则模式开关组合为最终查询文本。
/// - `file:` / `folder:` 去重按完整大小写无关 token 匹配；
/// - `regex_mode` 开启时保留过滤器在外，仅把剩余普通名称词包入 `regex:`。
pub(crate) fn compose_query(raw: &str, filter_kind: Option<Kind>, regex_mode: bool) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let tokens = tokenize_preserving_quotes(trimmed);
    let has_file_token = tokens.iter().any(|t| t.eq_ignore_ascii_case("file:"));
    let has_folder_token = tokens.iter().any(|t| t.eq_ignore_ascii_case("folder:"));
    let has_regex_token = tokens
        .iter()
        .any(|t| t.len() >= 6 && t[..6].eq_ignore_ascii_case("regex:"));

    let mut out = Vec::with_capacity(tokens.len() + 2);
    match filter_kind {
        Some(Kind::File) if !has_file_token => out.push("file:".to_owned()),
        Some(Kind::Folder) if !has_folder_token => out.push("folder:".to_owned()),
        _ => {}
    }

    if regex_mode && !has_regex_token {
        let mut name_parts = Vec::new();
        for token in tokens {
            if is_filter_token(token) {
                out.push(token.to_owned());
            } else {
                name_parts.push(token);
            }
        }
        if !name_parts.is_empty() {
            let expr = name_parts.join(" ");
            if expr.contains(char::is_whitespace) {
                out.push(format!("regex:\"{expr}\""));
            } else {
                out.push(format!("regex:{expr}"));
            }
        }
    } else {
        out.extend(tokens.into_iter().map(str::to_owned));
    }
    out.join(" ")
}

/// 独立 Everything 风格极速搜索浮层视图。
pub(crate) struct EverythingSearch {
    input: Entity<TextInput>,
    active_explorer: Option<WeakEntity<Explorer>>,
    /// 快速筛选类型：`None` 全部，`Some(Kind::File)` 仅文件，`Some(Kind::Folder)` 仅文件夹
    filter_kind: Option<Kind>,
    /// 排序维度：相关性 / 最新修改 / 最大文件
    sort_by: BestBy,
    /// 一键正则模式
    regex_mode: bool,
    /// 预计算展示行（含可选「相似匹配」分组分割行）
    rows: Vec<DisplayRow>,
    /// 实际命中条目数量（不含分割行）
    hit_count: usize,
    /// 最近一次查询耗时（毫秒）
    elapsed_ms: u64,
    /// 是否有后台查询正在执行
    searching: bool,
    /// 正则语法是否非法/未完成
    regex_invalid: bool,
    /// 当前键盘/鼠标高亮行索引（始终指向 `DisplayRow::Hit`）
    selected: usize,
    /// 虚拟列表滚动句柄
    scroll: UniformListScrollHandle,
    /// 代际号：防止较慢的旧查询结果覆盖新输入的结果
    generation: u64,
    /// 当前后台查询任务（drop 时自动置位取消令牌）
    search_task: Option<Task<()>>,
    /// 订阅输入框变化与全局索引状态更新
    _subscriptions: Vec<Subscription>,
}

impl EverythingSearch {
    pub(crate) fn new(
        active_explorer: WeakEntity<Explorer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| TextInput::new(t!("everything.placeholder").to_string(), cx));
        let input_sub = cx.subscribe_in(&input, window, |this, _, event, _, cx| match event {
            InputEvent::Changed => this.run_query(cx),
            InputEvent::Confirm => this.open_selected(cx),
            InputEvent::Cancel => cx.emit(EverythingSearchEvent::Dismissed),
        });
        let mut subscriptions = vec![input_sub];
        if let Some(global) = GlobalSearch::global(cx) {
            subscriptions.push(cx.observe(&global, |this, _, cx| {
                if this.hit_count == 0
                    && !this.searching
                    && !this.effective_query(cx).is_empty()
                    && index_state(cx).is_some()
                {
                    this.run_query(cx);
                } else {
                    cx.notify();
                }
            }));
        }
        let focus = input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        Self {
            input,
            active_explorer: Some(active_explorer),
            filter_kind: None,
            sort_by: BestBy::Match,
            regex_mode: false,
            rows: Vec::new(),
            hit_count: 0,
            elapsed_ms: 0,
            searching: false,
            regex_invalid: false,
            selected: 0,
            scroll: UniformListScrollHandle::new(),
            generation: 0,
            search_task: None,
            _subscriptions: subscriptions,
        }
    }

    /// 当前实际命中数（不含分割行）。
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "read by rendering tests to await async results")
    )]
    pub(crate) const fn hit_count(&self) -> usize {
        self.hit_count
    }

    fn effective_query(&self, cx: &App) -> String {
        let raw = self.input.read(cx).query_text();
        compose_query(&raw, self.filter_kind, self.regex_mode)
    }

    fn clear_results(&mut self) {
        self.rows.clear();
        self.hit_count = 0;
        self.elapsed_ms = 0;
        self.searching = false;
        self.selected = 0;
    }

    fn run_query(&mut self, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        let req_gen = self.generation;
        self.search_task = None;

        let query = self.effective_query(cx);
        if query.is_empty() {
            self.regex_invalid = false;
            self.clear_results();
            cx.notify();
            return;
        }

        let clock = crate::platform::sys::clock();
        let parsed = Query::parse(&query, clock);
        if parsed.regex_invalid {
            self.regex_invalid = true;
            self.clear_results();
            cx.notify();
            return;
        }
        self.regex_invalid = false;

        if index_state(cx).is_none() {
            self.clear_results();
            cx.notify();
            return;
        }
        let Some(global) = GlobalSearch::global(cx) else {
            self.clear_results();
            cx.notify();
            return;
        };
        let include_similar = self.sort_by == BestBy::Match;
        let Some(task) =
            global
                .read(cx)
                .search(query, OVERLAY_LIMIT, include_similar, self.sort_by, cx)
        else {
            self.clear_results();
            cx.notify();
            return;
        };

        self.searching = true;
        let started = Instant::now();
        cx.notify();
        self.search_task = Some(cx.spawn(async move |this, cx| {
            let found = task.await;
            let elapsed_ms = started.elapsed().as_millis() as u64;
            let _ = this.update(cx, |this, cx| {
                if this.generation != req_gen {
                    return;
                }
                let utc_offset = crate::platform::sys::clock().utc_offset;
                let (rows, hit_count) =
                    build_display_rows(found.exact, found.similar, OVERLAY_LIMIT, utc_offset);
                this.rows = rows;
                this.hit_count = hit_count;
                this.elapsed_ms = elapsed_ms;
                this.searching = false;
                this.selected = first_selectable_row(&this.rows).unwrap_or(0);
                this.scroll.scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            });
        }));
    }

    fn selected_hit(&self) -> Option<&IndexHit> {
        match self.rows.get(self.selected) {
            Some(DisplayRow::Hit(item)) => Some(&item.hit),
            _ => None,
        }
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if let Some(next) = step_selectable_row(&self.rows, self.selected, delta)
            && next != self.selected
        {
            self.selected = next;
            self.scroll
                .scroll_to_item(self.selected, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    fn open_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(hit) = self.selected_hit() {
            cx.emit(EverythingSearchEvent::Open(hit.path.clone(), hit.is_dir));
        }
    }

    fn on_up(&mut self, _: &EverythingUp, _: &mut Window, cx: &mut Context<Self>) {
        self.move_selection(-1, cx);
    }

    fn on_down(&mut self, _: &EverythingDown, _: &mut Window, cx: &mut Context<Self>) {
        self.move_selection(1, cx);
    }

    fn on_page_up(&mut self, _: &EverythingPageUp, _: &mut Window, cx: &mut Context<Self>) {
        self.move_selection(-PAGE_STEP.cast_signed(), cx);
    }

    fn on_page_down(&mut self, _: &EverythingPageDown, _: &mut Window, cx: &mut Context<Self>) {
        self.move_selection(PAGE_STEP.cast_signed(), cx);
    }

    fn on_reveal(&mut self, _: &EverythingReveal, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(hit) = self.selected_hit() {
            cx.emit(EverythingSearchEvent::Reveal(hit.path.clone()));
        }
    }

    fn on_split(&mut self, _: &EverythingSplit, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(hit) = self.selected_hit() {
            cx.emit(EverythingSearchEvent::OpenInSplit(
                hit.path.clone(),
                hit.is_dir,
            ));
        }
    }

    fn on_copy_path(&mut self, _: &EverythingCopyPath, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(hit) = self.selected_hit() {
            cx.emit(EverythingSearchEvent::CopyPath(hit.path.clone()));
        }
    }

    fn on_quick_look(&mut self, _: &EverythingQuickLook, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(hit) = self.selected_hit() {
            cx.emit(EverythingSearchEvent::QuickLook(hit.clone()));
        }
    }

    fn on_to_tab(&mut self, _: &EverythingToTab, _: &mut Window, cx: &mut Context<Self>) {
        let query = self.effective_query(cx);
        if !query.is_empty() {
            cx.emit(EverythingSearchEvent::OpenInTab(query));
        }
    }

    fn fill_example(&mut self, example: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            input.set_text(example, cx);
        });
        let focus = self.input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.run_query(cx);
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the filter chips, sort switch and view-all button share one toolbar row"
    )]
    fn render_chips(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let seg_item = |id: &'static str, label: String, active: bool| {
            segment(
                div()
                    .id(id)
                    .debug_selector(move || id.to_owned())
                    .px(theme::s_8())
                    .h(theme::scaled_px(24.))
                    .flex()
                    .items_center()
                    .text_size(theme::fs_12())
                    .cursor_pointer()
                    .when(active, |d| d.font_weight(theme::FW_STRONG))
                    .child(label),
                active,
                theme::text_muted(),
            )
        };

        let kind_group = Segmented::new()
            .child(
                seg_item(
                    "ev-kind-all",
                    t!("everything.filter.all").into_owned(),
                    self.filter_kind.is_none(),
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.filter_kind = None;
                    this.run_query(cx);
                })),
            )
            .child(
                seg_item(
                    "ev-kind-file",
                    t!("everything.filter.files").into_owned(),
                    self.filter_kind == Some(Kind::File),
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.filter_kind = Some(Kind::File);
                    this.run_query(cx);
                })),
            )
            .child(
                seg_item(
                    "ev-kind-folder",
                    t!("everything.filter.folders").into_owned(),
                    self.filter_kind == Some(Kind::Folder),
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.filter_kind = Some(Kind::Folder);
                    this.run_query(cx);
                })),
            );

        let sort_group = Segmented::new()
            .child(
                seg_item(
                    "ev-sort-match",
                    t!("everything.sort.match").into_owned(),
                    self.sort_by == BestBy::Match,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.sort_by = BestBy::Match;
                    this.run_query(cx);
                })),
            )
            .child(
                seg_item(
                    "ev-sort-newest",
                    t!("everything.sort.newest").into_owned(),
                    self.sort_by == BestBy::Newest,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.sort_by = BestBy::Newest;
                    this.run_query(cx);
                })),
            )
            .child(
                seg_item(
                    "ev-sort-largest",
                    t!("everything.sort.largest").into_owned(),
                    self.sort_by == BestBy::Largest,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.sort_by = BestBy::Largest;
                    this.run_query(cx);
                })),
            );

        let this_for_regex = cx.entity().downgrade();
        let regex_btn = Button::new("ev-regex-mode", t!("everything.filter.regex").into_owned())
            .size(ButtonSize::Small)
            .variant(if self.regex_mode {
                ButtonVariant::Primary
            } else {
                ButtonVariant::Standard
            })
            .on_click(move |_: &ClickEvent, _, cx| {
                let _ = this_for_regex.update(cx, |this, cx| {
                    this.regex_mode = !this.regex_mode;
                    this.run_query(cx);
                });
            });

        let has_query = !self.effective_query(cx).is_empty();
        let this_for_tab = cx.entity().downgrade();
        div()
            .px(theme::s_16())
            .py(theme::s_8())
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(theme::s_8())
            .border_b_1()
            .border_color(theme::line())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::s_8())
                    .child(kind_group)
                    .child(regex_btn)
                    .child(sort_group),
            )
            .when(has_query, |d| {
                d.child(
                    Button::new("ev-open-tab", t!("everything.view_all_in_tab").into_owned())
                        .size(ButtonSize::Small)
                        .variant(ButtonVariant::Subtle)
                        .on_click(move |_: &ClickEvent, _, cx| {
                            let _ = this_for_tab.update(cx, |this, cx| {
                                let q = this.effective_query(cx);
                                if !q.is_empty() {
                                    cx.emit(EverythingSearchEvent::OpenInTab(q));
                                }
                            });
                        }),
                )
            })
    }

    fn render_empty_state(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.effective_query(cx);
        if self.regex_invalid {
            return div()
                .p(theme::s_16())
                .text_size(theme::fs_13())
                .text_color(theme::danger())
                .child(t!("everything.error.invalid_regex").into_owned())
                .into_any_element();
        }
        if !query.is_empty() {
            let state = index_state(cx);
            let msg = if self.searching {
                t!("everything.state.searching").into_owned()
            } else {
                match state {
                    Some(st) if st.count.is_none() => t!("everything.state.building").into_owned(),
                    None => t!("everything.state.disabled").into_owned(),
                    Some(_) => t!("everything.state.no_results").into_owned(),
                }
            };
            let enable_btn = (state.is_none() && GlobalSearch::global(cx).is_some()).then(|| {
                Button::new(
                    "ev-enable-index",
                    t!("everything.enable_index").into_owned(),
                )
                .size(ButtonSize::Small)
                .variant(ButtonVariant::Primary)
                .on_click(|_: &ClickEvent, _, cx| GlobalSearch::enable(cx))
            });
            return div()
                .px(theme::s_16())
                .py(theme::s_32())
                .flex()
                .flex_col()
                .items_center()
                .gap(theme::s_12())
                .text_size(theme::fs_13())
                .text_color(theme::text_subtle())
                .child(msg)
                .children(enable_btn)
                .into_any_element();
        }

        div()
            .p(theme::s_16())
            .flex()
            .flex_col()
            .gap(theme::s_12())
            .child(
                div()
                    .text_size(theme::fs_12())
                    .font_weight(theme::FW_STRONG)
                    .text_color(theme::text_muted())
                    .child(t!("everything.examples_heading").into_owned()),
            )
            .child(
                div().flex().flex_col().gap(theme::s_4()).children(
                    SYNTAX_EXAMPLES
                        .into_iter()
                        .enumerate()
                        .map(|(ix, (cmd, describe))| {
                            let desc = describe();
                            div()
                                .id(("ev-example", ix))
                                .px(theme::s_12())
                                .py(theme::s_8())
                                .flex()
                                .items_center()
                                .justify_between()
                                .rounded(theme::r_8())
                                .cursor_pointer()
                                .hover(|s| s.bg(theme::wash()))
                                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    this.fill_example(cmd, window, cx);
                                }))
                                .child(
                                    div()
                                        .text_size(theme::fs_13())
                                        .text_color(theme::signal())
                                        .child(cmd),
                                )
                                .child(
                                    div()
                                        .text_size(theme::fs_12())
                                        .text_color(theme::text_subtle())
                                        .child(desc),
                                )
                        }),
                ),
            )
            .into_any_element()
    }

    fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (index_text, live) = match index_state(cx) {
            Some(st) => {
                let text = match (st.count, st.scanning) {
                    (Some(c), Some(s)) => tn!(
                        "everything.index.indexed_updating",
                        c,
                        updating = format_count(s)
                    )
                    .into_owned(),
                    (Some(c), None) => tn!("everything.index.indexed", c).into_owned(),
                    (None, Some(s)) => tn!("everything.index.building_count", s).into_owned(),
                    (None, None) => t!("everything.index.preparing").into_owned(),
                };
                (text, st.live)
            }
            None => (t!("everything.index.disabled").into_owned(), false),
        };
        let live_suffix = if live {
            t!("everything.footer.live").into_owned()
        } else {
            String::new()
        };
        let index_line = format!("{index_text}{live_suffix}");
        let status_summary = if self.searching {
            t!("everything.footer.searching", index = index_text.as_str()).into_owned()
        } else if self.hit_count > 0 {
            let suffix = if self.hit_count >= OVERLAY_LIMIT {
                "+"
            } else {
                ""
            };
            let shown = format!("{}{suffix}", format_count(self.hit_count));
            tn!(
                "everything.footer.hits",
                self.hit_count,
                shown = shown,
                ms = self.elapsed_ms,
                index = index_line.as_str()
            )
            .into_owned()
        } else {
            index_line
        };

        div()
            .px(theme::s_16())
            .py(theme::s_8())
            .flex()
            .items_center()
            .justify_between()
            .gap(theme::s_12())
            .border_t_1()
            .border_color(theme::line())
            .text_size(theme::fs_11())
            .text_color(theme::text_subtle())
            .child(
                div()
                    .id("ev-index-status")
                    .flex()
                    .items_center()
                    .gap(theme::s_4())
                    .cursor_pointer()
                    .hover(|s| s.text_color(theme::text()))
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                        cx.emit(EverythingSearchEvent::OpenSearchSettings);
                    }))
                    .child(
                        svg()
                            .path(Icon::Settings.path())
                            .size(theme::scaled_px(12.))
                            .text_color(theme::text_subtle()),
                    )
                    .child(status_summary),
            )
            .child(
                div()
                    .flex_none()
                    .child(t!("everything.shortcuts").into_owned()),
            )
    }
}

impl Focusable for EverythingSearch {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

impl EverythingSearch {
    fn render_results(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let row_count = self.rows.len();
        let hit_count = self.hit_count;
        if row_count == 0 {
            return div()
                .id("everything-results")
                .role(gpui::Role::ListBox)
                .aria_size_of_set(0)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .py(theme::s_4())
                .flex()
                .flex_col()
                .child(self.render_empty_state(cx))
                .into_any_element();
        }
        let min_list_h = (row_height() * (row_count.min(8) as f32)).min(theme::scaled_px(360.));
        let list = uniform_list(
            "everything-results",
            row_count,
            cx.processor(move |this, range: Range<usize>, _window, cx| {
                range
                    .filter_map(|ix| {
                        let row = this.rows.get(ix)?;
                        Some(rows::render_display_row(
                            ix,
                            row,
                            ix == this.selected,
                            this.active_explorer.clone(),
                            cx,
                        ))
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h(min_list_h)
        .py(theme::s_4());
        div()
            .id("everything-results-box")
            .role(gpui::Role::ListBox)
            .aria_size_of_set(hit_count)
            .flex_1()
            .min_h(min_list_h)
            .flex()
            .flex_col()
            .child(list)
            .into_any_element()
    }
}

impl Render for EverythingSearch {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel_h = (window.viewport_size().height - theme::scaled_px(140.))
            .max(theme::scaled_px(280.))
            .min(theme::scaled_px(620.));
        let list_body = self.render_results(cx);

        div()
            .id("everything-search")
            .debug_selector(|| "everything-search".to_owned())
            .a11y(gpui::Role::Dialog, t!("everything.title"))
            .key_context(CONTEXT)
            .on_action(cx.listener(Self::on_up))
            .on_action(cx.listener(Self::on_down))
            .on_action(cx.listener(Self::on_page_up))
            .on_action(cx.listener(Self::on_page_down))
            .on_action(cx.listener(Self::on_reveal))
            .on_action(cx.listener(Self::on_split))
            .on_action(cx.listener(Self::on_copy_path))
            .on_action(cx.listener(Self::on_quick_look))
            .on_action(cx.listener(Self::on_to_tab))
            .w(theme::width_for_text(840.))
            .max_w(window.viewport_size().width - theme::s_16() * 2.)
            .max_h(panel_h)
            .flex()
            .flex_col()
            .rounded(theme::r_12())
            .bg(theme::overlay())
            .shadow(theme::elev_3())
            .overflow_hidden()
            .ui_font()
            .text_size(theme::fs_14())
            .text_color(theme::text())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .h(theme::height_for_text(52., 1., 15.))
                    .px(theme::s_16())
                    .flex()
                    .items_center()
                    .gap(theme::s_12())
                    .text_size(theme::fs_15())
                    .border_b_1()
                    .border_color(theme::line())
                    .child(
                        svg()
                            .path(Icon::Bolt.path())
                            .size(theme::icon())
                            .flex_none()
                            .text_color(theme::signal()),
                    )
                    .child(div().flex_1().min_w_0().child(self.input.clone()))
                    .child(
                        div()
                            .id("ev-close")
                            .p(theme::s_4())
                            .rounded(theme::r_8())
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::wash()))
                            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                                cx.emit(EverythingSearchEvent::Dismissed);
                            }))
                            .child(
                                svg()
                                    .path(Icon::Close.path())
                                    .size(theme::scaled_px(14.))
                                    .text_color(theme::text_subtle()),
                            ),
                    ),
            )
            .child(self.render_chips(cx))
            .child(list_body)
            .child(self.render_footer(cx))
    }
}
