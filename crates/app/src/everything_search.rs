// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! LiteExplorer 独立 Everything 风格极速全盘搜索浮层（Ctrl+E 呼出）。
//!
//! - 纯原生驱动：直接复用内置 `GlobalSearch`（`arke_core::index_service::IndexSet`），
//!   不依赖外部 Voidtools Everything。
//! - 完整语法支持：`ext:`、`size:`、`dm:`、`type:`、`file:`、`folder:`、`!` 排除、
//!   `|` 或逻辑、`path:` 路径过滤、`regex:` 正则匹配。
//! - 全键盘直达：Enter 打开、Ctrl+Enter 定位、Shift+Enter 分屏、Ctrl+Shift+C 复制路径、
//!   Tab 转入标签页查看全部、Esc 关闭。

use std::ops::Range;
use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use arke_core::filetype::{FileKind, kind_for_extension};
use arke_core::format::format_size;
use arke_core::index::IndexHit;
use arke_core::index_query::{BestBy, Kind, Query};
use arke_core::time::civil_from_days;
use gpui::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, HighlightStyle,
    KeyBinding, MouseButton, ScrollHandle, SharedString, StyledText, Subscription, Task, Window,
    actions, div, prelude::*, svg,
};

use crate::a11y::A11yExt as _;
use crate::assets::Icon;
use crate::global_search::GlobalSearch;
use crate::text_input::{InputEvent, TextInput};
use crate::theme::{self, UiFont as _};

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
    ]
);

const CONTEXT: &str = "EverythingSearch";
/// 浮层展示的最大命中数（保持高密度流畅滚动；更多结果按 Tab 转入标签页查看）
const OVERLAY_LIMIT: usize = 100;
/// 翻页步长
const PAGE_STEP: usize = 10;
/// 语法速查示例（点击直接填入输入框）
const SYNTAX_EXAMPLES: [(&str, &str); 4] = [
    ("ext:pdf;docx dm:7d", "近 7 天的文档"),
    ("*.png | *.jpg", "图片多后缀或逻辑"),
    ("path:downloads !tmp", "指定路径并排除 tmp"),
    (r"regex:^2026.*", "正则匹配 2026 开头"),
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
    ]);
}

/// 浮层向 `Workspace` 发出的操作事件。
#[derive(Clone, Debug)]
pub(crate) enum EverythingSearchEvent {
    /// 打开目标（文件夹开标签页，文件用系统默认程序打开）。
    Open(PathBuf, bool),
    /// 在文件夹中定位并选中目标项。
    Reveal(PathBuf),
    /// 在分屏中打开目标文件夹（文件则打开其父目录）。
    OpenInSplit(PathBuf),
    /// 复制选中项完整路径到剪贴板。
    CopyPath(PathBuf),
    /// 将当前查询转入活动标签页的全电脑搜索视图查看全部结果。
    OpenInTab(String),
    /// 跳转至设置 › 搜索（可启停索引或安装 NTFS MFT/USN 实时服务）。
    OpenSearchSettings,
    /// 关闭浮层。
    Dismissed,
}

impl EventEmitter<EverythingSearchEvent> for EverythingSearch {}

/// 独立 Everything 风格极速搜索浮层视图。
pub(crate) struct EverythingSearch {
    input: Entity<TextInput>,
    /// 快速筛选类型：`None` 全部，`Some(Kind::File)` 仅文件，`Some(Kind::Folder)` 仅文件夹
    filter_kind: Option<Kind>,
    /// 一键正则模式：开启时自动将不含 `regex:` 的输入包装为 `regex:<query>`
    regex_mode: bool,
    /// 当前命中列表（按匹配度/常用度排序）
    hits: Vec<IndexHit>,
    /// 最近一次查询耗时（毫秒）
    elapsed_ms: u64,
    /// 是否有后台查询正在执行
    searching: bool,
    /// 正则语法是否非法/未完成
    regex_invalid: bool,
    /// 当前键盘/鼠标高亮行索引
    selected: usize,
    /// 列表滚动句柄
    scroll: ScrollHandle,
    /// 代际号：防止较慢的旧查询结果覆盖新输入的结果
    generation: u64,
    /// 当前后台查询任务（drop 时自动置位取消令牌）
    search_task: Option<Task<()>>,
    /// 订阅输入框变化与全局索引状态更新
    _subscriptions: Vec<Subscription>,
}

impl EverythingSearch {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            TextInput::new(
                "极速全盘搜索：支持 ext: · size: · dm: · path: · regex: · !排除 · |或",
                cx,
            )
        });
        let input_sub = cx.subscribe_in(&input, window, |this, _, event, _, cx| match event {
            InputEvent::Changed => this.run_query(cx),
            InputEvent::Confirm => this.open_selected(cx),
            InputEvent::Cancel => cx.emit(EverythingSearchEvent::Dismissed),
        });
        let mut subscriptions = vec![input_sub];
        // 订阅 GlobalSearch 以在首轮索引建立过程中实时刷新底部计数
        if let Some(global) = GlobalSearch::global(cx) {
            subscriptions.push(cx.observe(&global, |this, _, cx| {
                // 索引刚从无到有且输入框已有内容时，自动补跑一次查询
                if this.hits.is_empty() && !this.searching && !this.effective_query(cx).is_empty() {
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
            filter_kind: None,
            regex_mode: false,
            hits: Vec::new(),
            elapsed_ms: 0,
            searching: false,
            regex_invalid: false,
            selected: 0,
            scroll: ScrollHandle::new(),
            generation: 0,
            search_task: None,
            _subscriptions: subscriptions,
        }
    }

    /// 计算实际送入检索引擎的完整查询文本（叠加顶部胶囊筛选和正则开关）。
    fn effective_query(&self, cx: &App) -> String {
        let raw = self.input.read(cx).query_text();
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        let mut parts: Vec<String> = Vec::with_capacity(2);
        match self.filter_kind {
            Some(Kind::File) if !trimmed.contains("file:") => parts.push("file:".to_owned()),
            Some(Kind::Folder) if !trimmed.contains("folder:") => parts.push("folder:".to_owned()),
            _ => {}
        }
        if self.regex_mode && !trimmed.to_ascii_lowercase().contains("regex:") {
            let quoted = if trimmed.contains(char::is_whitespace) {
                format!("regex:\"{trimmed}\"")
            } else {
                format!("regex:{trimmed}")
            };
            parts.push(quoted);
        } else {
            parts.push(trimmed.to_owned());
        }
        parts.join(" ")
    }

    /// 触发一次异步全盘搜索（自动取消上一代未完成的查询）。
    fn run_query(&mut self, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        let req_gen = self.generation;
        self.search_task = None;

        let query = self.effective_query(cx);
        if query.is_empty() {
            self.hits.clear();
            self.elapsed_ms = 0;
            self.searching = false;
            self.regex_invalid = false;
            self.selected = 0;
            cx.notify();
            return;
        }

        let clock = crate::platform::sys::clock();
        let parsed = Query::parse(&query, clock);
        if parsed.regex_invalid {
            self.hits.clear();
            self.elapsed_ms = 0;
            self.searching = false;
            self.regex_invalid = true;
            self.selected = 0;
            cx.notify();
            return;
        }
        self.regex_invalid = false;

        let Some(global) = GlobalSearch::global(cx) else {
            self.hits.clear();
            self.searching = false;
            cx.notify();
            return;
        };
        let Some(task) = global
            .read(cx)
            .search(query, OVERLAY_LIMIT, true, BestBy::Match, cx)
        else {
            self.hits.clear();
            self.searching = false;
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
                let mut hits = found.exact;
                if let Some(similar) = found.similar
                    && hits.len() < OVERLAY_LIMIT
                {
                    let remain = OVERLAY_LIMIT - hits.len();
                    hits.extend(similar.into_iter().take(remain));
                }
                this.hits = hits;
                this.elapsed_ms = elapsed_ms;
                this.searching = false;
                this.selected = 0;
                this.scroll.scroll_to_item(0);
                cx.notify();
            });
        }));
    }

    fn selected_hit(&self) -> Option<&IndexHit> {
        self.hits.get(self.selected)
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.hits.is_empty() {
            return;
        }
        let max = self.hits.len().saturating_sub(1);
        let next = if delta.is_negative() {
            self.selected.saturating_sub(delta.unsigned_abs())
        } else {
            self.selected.saturating_add(delta as usize).min(max)
        };
        if next != self.selected {
            self.selected = next;
            self.scroll.scroll_to_item(self.selected);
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
            cx.emit(EverythingSearchEvent::OpenInSplit(hit.path.clone()));
        }
    }

    fn on_copy_path(&mut self, _: &EverythingCopyPath, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(hit) = self.selected_hit() {
            cx.emit(EverythingSearchEvent::CopyPath(hit.path.clone()));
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

    fn render_chips(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chip = |id: &'static str, label: &'static str, active: bool| {
            div()
                .id(id)
                .px(theme::s_8())
                .h(theme::scaled_px(24.))
                .flex()
                .items_center()
                .rounded(theme::r_8())
                .text_size(theme::fs_12())
                .cursor_pointer()
                .border_1()
                .when(active, |d| {
                    d.bg(theme::signal_wash())
                        .border_color(theme::signal_line())
                        .text_color(theme::signal())
                        .font_weight(theme::FW_STRONG)
                })
                .when(!active, |d| {
                    d.border_color(theme::line())
                        .text_color(theme::text_muted())
                        .hover(|s| s.bg(theme::wash()))
                })
                .child(label)
        };
        let query = self.effective_query(cx);
        let has_query = !query.is_empty();
        div()
            .px(theme::s_16())
            .py(theme::s_8())
            .flex()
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
                    .child(
                        chip("ev-kind-all", "全部", self.filter_kind.is_none()).on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.filter_kind = None;
                                this.run_query(cx);
                            }),
                        ),
                    )
                    .child(
                        chip("ev-kind-file", "文件", self.filter_kind == Some(Kind::File))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.filter_kind = Some(Kind::File);
                                this.run_query(cx);
                            })),
                    )
                    .child(
                        chip(
                            "ev-kind-folder",
                            "文件夹",
                            self.filter_kind == Some(Kind::Folder),
                        )
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.filter_kind = Some(Kind::Folder);
                            this.run_query(cx);
                        })),
                    )
                    .child(
                        chip("ev-regex-mode", ".* 正则", self.regex_mode).on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.regex_mode = !this.regex_mode;
                                this.run_query(cx);
                            },
                        )),
                    ),
            )
            .when(has_query, |d| {
                d.child(
                    div()
                        .id("ev-open-tab")
                        .px(theme::s_8())
                        .h(theme::scaled_px(24.))
                        .flex()
                        .items_center()
                        .gap(theme::s_4())
                        .rounded(theme::r_8())
                        .text_size(theme::fs_12())
                        .text_color(theme::signal())
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::signal_wash()))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            let q = this.effective_query(cx);
                            if !q.is_empty() {
                                cx.emit(EverythingSearchEvent::OpenInTab(q));
                            }
                        }))
                        .child("在标签页查看全部 (Tab)"),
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
                .child("正则表达式格式尚未完成或无效，请检查括号与转义字符。")
                .into_any_element();
        }
        if !query.is_empty() {
            let msg = if self.searching {
                "正在检索全盘索引..."
            } else {
                match GlobalSearch::global(cx).map(|g| g.read(cx).status) {
                    Some(st) if st.count.is_none() => {
                        "正在建立全盘索引，完成后将自动展示匹配结果..."
                    }
                    None => "全盘索引尚未启用，请前往「设置 › 搜索」开启。",
                    Some(_) => "没有找到匹配的文件或文件夹，试试放宽条件或使用通配符。",
                }
            };
            return div()
                .px(theme::s_16())
                .py(theme::s_32())
                .flex()
                .flex_col()
                .items_center()
                .gap(theme::s_8())
                .text_size(theme::fs_13())
                .text_color(theme::text_subtle())
                .child(msg)
                .into_any_element();
        }

        // 输入框为空时展示 Everything 语法速查与可点击示例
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
                    .child("Everything 语法速查（点击示例立即试用）"),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::s_4())
                    .children(SYNTAX_EXAMPLES.into_iter().enumerate().map(|(ix, (cmd, desc))| {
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
                    })),
            )
            .into_any_element()
    }

    #[expect(
        clippy::too_many_lines,
        reason = "single row layout keeps icon, highlighted name, path, size and date together"
    )]
    fn render_row(&self, ix: usize, hit: &IndexHit, cx: &mut Context<Self>) -> impl IntoElement {
        let active = ix == self.selected;
        let name = hit
            .path
            .file_name()
            .map_or_else(|| hit.path.display().to_string(), |n| n.to_string_lossy().into_owned());
        let parent = hit
            .path
            .parent()
            .map_or_else(String::new, |p| p.display().to_string());
        let mark = HighlightStyle {
            color: Some(theme::signal().into()),
            font_weight: Some(theme::FW_STRONG),
            ..HighlightStyle::default()
        };
        let valid_highlights: Vec<(Range<usize>, HighlightStyle)> = hit
            .highlights
            .iter()
            .filter(|r| r.start < r.end && r.end <= name.len() && name.is_char_boundary(r.start) && name.is_char_boundary(r.end))
            .map(|r| (r.clone(), mark))
            .collect();
        let name_el = if valid_highlights.is_empty() {
            div().truncate().child(name).into_any_element()
        } else {
            StyledText::new(SharedString::from(name))
                .with_highlights(valid_highlights)
                .into_any_element()
        };

        let icon = if hit.is_dir {
            svg()
                .path(Icon::Folder.path())
                .size(theme::icon())
                .flex_none()
                .text_color(theme::signal())
                .into_any_element()
        } else {
            let ext = hit
                .path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let kind = kind_for_extension(&ext);
            let tint = match kind {
                FileKind::Image | FileKind::Video => theme::text(),
                _ => theme::text_muted(),
            };
            svg()
                .path(Icon::FileExt.path())
                .size(theme::icon())
                .flex_none()
                .text_color(tint)
                .into_any_element()
        };

        let size_text = if hit.is_dir {
            String::new()
        } else {
            format_size(hit.size)
        };
        let utc_offset = crate::platform::sys::clock().utc_offset;
        let date_text = hit
            .modified
            .map_or_else(String::new, |t| format_modified_short(t, utc_offset));
        let path_for_open = hit.path.clone();
        let is_dir = hit.is_dir;

        div()
            .id(("ev-row", ix))
            .aria_selected(active)
            .aria_position_in_set(ix)
            .h(theme::scaled_px(44.))
            .mx(theme::s_4())
            .px(theme::s_12())
            .flex()
            .items_center()
            .gap(theme::s_12())
            .rounded(theme::r_8())
            .cursor_pointer()
            .when(active, |d| d.bg(theme::list_selection(true)))
            .when(!active, |d| d.hover(|s| s.bg(theme::wash())))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.selected = ix;
                if event.click_count() >= 2 {
                    cx.emit(EverythingSearchEvent::Open(path_for_open.clone(), is_dir));
                } else {
                    cx.notify();
                }
            }))
            .child(icon)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(
                        div()
                            .text_size(theme::fs_13())
                            .text_color(theme::text())
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(name_el),
                    )
                    .child(
                        div()
                            .text_size(theme::fs_11())
                            .text_color(theme::text_subtle())
                            .truncate()
                            .child(parent),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .w(theme::scaled_px(76.))
                    .text_right()
                    .text_size(theme::fs_11())
                    .text_color(theme::text_muted())
                    .child(size_text),
            )
            .child(
                div()
                    .flex_none()
                    .w(theme::scaled_px(116.))
                    .text_right()
                    .text_size(theme::fs_11())
                    .text_color(theme::text_subtle())
                    .child(date_text),
            )
    }

    fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (index_text, live) = match GlobalSearch::global(cx) {
            Some(global) => {
                let g = global.read(cx);
                let st = g.status;
                let text = match (st.count, st.scanning) {
                    (Some(c), Some(s)) => format!("已索引 {} 项（更新中 {}）", format_count(c), format_count(s)),
                    (Some(c), None) => format!("已索引 {} 项", format_count(c)),
                    (None, Some(s)) => format!("正在建立全盘索引：{} 项", format_count(s)),
                    (None, None) => "全盘索引准备中...".to_owned(),
                };
                (text, st.live)
            }
            None => ("索引未开启".to_owned(), false),
        };
        let status_summary = if self.searching {
            format!("检索中... · {index_text}")
        } else if !self.hits.is_empty() {
            let suffix = if self.hits.len() >= OVERLAY_LIMIT { "+" } else { "" };
            format!(
                "命中 {}{suffix} 项 · {} ms · {index_text}{}",
                self.hits.len(),
                self.elapsed_ms,
                if live { " · USN 实时" } else { "" }
            )
        } else {
            format!("{index_text}{}", if live { " · USN 实时" } else { "" })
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
                    .child("Enter 打开 · Ctrl+Enter 定位 · Shift+Enter 分屏 · Ctrl+Shift+C 复制路径 · Esc 关闭"),
            )
    }
}

impl Focusable for EverythingSearch {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

impl Render for EverythingSearch {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.hits.len();
        let rows: Vec<_> = self
            .hits
            .iter()
            .enumerate()
            .map(|(ix, hit)| self.render_row(ix, hit, cx).into_any_element())
            .collect();
        let panel_h = (window.viewport_size().height - theme::scaled_px(140.))
            .max(theme::scaled_px(280.))
            .min(theme::scaled_px(620.));
        div()
            .id("everything-search")
            .debug_selector(|| "everything-search".to_owned())
            .a11y(gpui::Role::Dialog, "极速全盘搜索")
            .key_context(CONTEXT)
            .on_action(cx.listener(Self::on_up))
            .on_action(cx.listener(Self::on_down))
            .on_action(cx.listener(Self::on_page_up))
            .on_action(cx.listener(Self::on_page_down))
            .on_action(cx.listener(Self::on_reveal))
            .on_action(cx.listener(Self::on_split))
            .on_action(cx.listener(Self::on_copy_path))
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
            // 顶部大号搜索框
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
            // 快捷筛选胶囊条
            .child(self.render_chips(cx))
            // 结果列表或空状态
            .child(
                div()
                    .id("everything-results")
                    .role(gpui::Role::ListBox)
                    .aria_size_of_set(count)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .py(theme::s_4())
                    .flex()
                    .flex_col()
                    .when(count == 0, |d| d.child(self.render_empty_state(cx)))
                    .children(rows),
            )
            // 底部状态栏
            .child(self.render_footer(cx))
    }
}

/// 将大整数格式化为带千位分隔符的字符串（例如 `428,120`）。
fn format_count(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// 将文件修改时间格式化为紧凑的本地日期时间（`YYYY-MM-DD HH:MM`）。
fn format_modified_short(time: SystemTime, utc_offset: i64) -> String {
    let secs = time
        .duration_since(UNIX_EPOCH)
        .map_or(0i64, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    let local = secs.saturating_add(utc_offset);
    let day = local.div_euclid(86_400);
    let tod = local.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(day);
    let hour = tod / 3600;
    let min = (tod % 3600) / 60;
    format!("{y:04}-{m:02}-{d:02} {hour:02}:{min:02}")
}
