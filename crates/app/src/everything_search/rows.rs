// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Everything 极速搜索浮层的预计算展示行模型、高亮构建、虚拟列表单行渲染与原生拖拽支持。

use std::ops::Range;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use arke_core::filetype::{FileKind, kind_for_extension};
use arke_core::format::format_size;
use arke_core::index::IndexHit;
use arke_core::time::civil_from_days;
use gpui::{
    AnyElement, ClickEvent, Context, HighlightStyle, SharedString, StyledText, WeakEntity, div,
    prelude::*, svg,
};
use rust_i18n::t;

use super::{EverythingSearch, EverythingSearchEvent};
use crate::assets::Icon;
use crate::components::{IconButton, IconButtonSize};
use crate::explorer::{DragPreview, DraggedFiles, Explorer, ShelfDrag};
use crate::theme;

/// 预计算的单个命中项展示数据，避免上下键切换高亮或滚动时每帧重算路径、大小与时间文本。
#[derive(Clone, Debug)]
pub(super) struct PrecomputedHit {
    pub(super) hit: IndexHit,
    pub(super) name: String,
    pub(super) parent: String,
    pub(super) size_text: String,
    pub(super) date_text: String,
    pub(super) kind: FileKind,
}

impl PrecomputedHit {
    pub(super) fn from_hit(hit: IndexHit, utc_offset: i64) -> Self {
        let name = hit.path.file_name().map_or_else(
            || hit.path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let parent = hit
            .path
            .parent()
            .map_or_else(String::new, |p| p.display().to_string());
        let kind = if hit.is_dir {
            FileKind::Folder
        } else {
            let ext = hit
                .path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            kind_for_extension(&ext)
        };
        let size_text = if hit.is_dir {
            String::new()
        } else {
            format_size(hit.size)
        };
        let date_text = hit
            .modified
            .map_or_else(String::new, |tm| format_modified_short(tm, utc_offset));
        Self {
            hit,
            name,
            parent,
            size_text,
            date_text,
            kind,
        }
    }
}

/// 虚拟列表行项：精确与相似结果之间插入等高分组分割行，保证 `uniform_list` 行高一致。
#[derive(Clone, Debug)]
pub(super) enum DisplayRow {
    Hit(PrecomputedHit),
    SimilarDivider,
}

/// 按上限组装展示行列表；仅当精确命中与相似命中同时非空时插入「相似匹配」分割行。
pub(super) fn build_display_rows(
    exact: Vec<IndexHit>,
    similar: Option<Vec<IndexHit>>,
    limit: usize,
    utc_offset: i64,
) -> (Vec<DisplayRow>, usize) {
    let mut rows = Vec::with_capacity(limit + 1);
    let mut hit_count = 0usize;
    for hit in exact.into_iter().take(limit) {
        rows.push(DisplayRow::Hit(PrecomputedHit::from_hit(hit, utc_offset)));
        hit_count += 1;
    }
    if let Some(sim) = similar
        && hit_count < limit
    {
        let remain = limit - hit_count;
        let sim_items: Vec<IndexHit> = sim.into_iter().take(remain).collect();
        if !sim_items.is_empty() {
            if hit_count > 0 {
                rows.push(DisplayRow::SimilarDivider);
            }
            for hit in sim_items {
                rows.push(DisplayRow::Hit(PrecomputedHit::from_hit(hit, utc_offset)));
                hit_count += 1;
            }
        }
    }
    (rows, hit_count)
}

/// 返回从 `from` 起按方向 `delta` 跳过 `SimilarDivider` 后的目标行索引。
pub(super) fn step_selectable_row(rows: &[DisplayRow], from: usize, delta: isize) -> Option<usize> {
    if rows.is_empty() {
        return None;
    }
    let current = from.min(rows.len() - 1);
    if delta == 0 {
        return matches!(rows.get(current), Some(DisplayRow::Hit(_)))
            .then_some(current)
            .or_else(|| first_selectable_row(rows));
    }
    let mut remaining = delta.unsigned_abs();
    let mut pos = current;
    let mut last_hit = matches!(rows.get(pos), Some(DisplayRow::Hit(_))).then_some(pos);
    while remaining > 0 {
        let next = if delta.is_negative() {
            let Some(prev) = (0..pos)
                .rev()
                .find(|&ix| matches!(rows.get(ix), Some(DisplayRow::Hit(_))))
            else {
                break;
            };
            prev
        } else {
            let Some(nxt) = ((pos + 1)..rows.len())
                .find(|&ix| matches!(rows.get(ix), Some(DisplayRow::Hit(_))))
            else {
                break;
            };
            nxt
        };
        pos = next;
        last_hit = Some(pos);
        remaining -= 1;
    }
    last_hit
}

/// 返回第一条可选择的命中行索引。
pub(super) fn first_selectable_row(rows: &[DisplayRow]) -> Option<usize> {
    rows.iter()
        .position(|row| matches!(row, DisplayRow::Hit(_)))
}

/// 统一行高（`uniform_list` 要求命中行与分割行等高，避免滚动偏移错位）。
pub(super) fn row_height() -> gpui::Pixels {
    theme::scaled_px(44.)
}

/// 渲染一条展示行（命中行或「相似匹配」分割行）。
#[expect(
    clippy::too_many_lines,
    reason = "single virtual list row keeps icon, highlights, preview trigger, drag-out and metadata together"
)]
pub(super) fn render_display_row(
    ix: usize,
    row: &DisplayRow,
    active: bool,
    active_explorer: Option<WeakEntity<Explorer>>,
    cx: &mut Context<EverythingSearch>,
) -> AnyElement {
    match row {
        DisplayRow::SimilarDivider => div()
            .id(("ev-divider", ix))
            .h(row_height())
            .mx(theme::s_4())
            .px(theme::s_12())
            .flex()
            .items_center()
            .gap(theme::s_8())
            .child(
                div()
                    .text_size(theme::fs_11())
                    .font_weight(theme::FW_STRONG)
                    .text_color(theme::text_subtle())
                    .child(t!("everything.similar_heading").into_owned()),
            )
            .child(div().flex_1().h(theme::scaled_px(1.)).bg(theme::line()))
            .into_any_element(),
        DisplayRow::Hit(item) => {
            let hit = &item.hit;
            let mark = HighlightStyle {
                color: Some(theme::signal().into()),
                font_weight: Some(theme::FW_STRONG),
                ..HighlightStyle::default()
            };
            let valid_highlights: Vec<(Range<usize>, HighlightStyle)> = hit
                .highlights
                .iter()
                .filter(|r| {
                    r.start < r.end
                        && r.end <= item.name.len()
                        && item.name.is_char_boundary(r.start)
                        && item.name.is_char_boundary(r.end)
                })
                .map(|r| (r.clone(), mark))
                .collect();
            let name_el = if valid_highlights.is_empty() {
                div().truncate().child(item.name.clone()).into_any_element()
            } else {
                StyledText::new(SharedString::from(item.name.clone()))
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
                let tint = match item.kind {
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

            let path_for_open = hit.path.clone();
            let is_dir = hit.is_dir;
            let hit_for_look = hit.clone();
            let this_for_look = cx.entity().downgrade();
            let preview_btn = IconButton::new(
                ("ev-ql", ix),
                Icon::Preview,
                t!("everything.quick_look").into_owned(),
            )
            .size(IconButtonSize::Compact)
            .quiet()
            .on_click(move |_: &ClickEvent, _, cx| {
                let hit = hit_for_look.clone();
                let _ = this_for_look.update(cx, |_, cx| {
                    cx.emit(EverythingSearchEvent::QuickLook(hit));
                });
            });

            let base_row = div()
                .id(("ev-row", ix))
                .aria_selected(active)
                .aria_position_in_set(ix)
                .h(row_height())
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
                                .child(item.parent.clone()),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .w(theme::scaled_px(76.))
                        .text_right()
                        .text_size(theme::fs_11())
                        .text_color(theme::text_muted())
                        .child(item.size_text.clone()),
                )
                .child(
                    div()
                        .flex_none()
                        .w(theme::scaled_px(116.))
                        .text_right()
                        .text_size(theme::fs_11())
                        .text_color(theme::text_subtle())
                        .child(item.date_text.clone()),
                )
                .child(div().flex_none().child(preview_btn));

            // 复用 Shelf 拖拽载荷，支持直接从搜索浮层将结果拖入窗格、侧边栏或外部应用。
            if let Some(source) = active_explorer {
                let dragged = DraggedFiles::from_shelf(
                    source,
                    ShelfDrag {
                        paths: Arc::new(vec![hit.path.clone()]),
                        kind: item.kind,
                    },
                );
                base_row
                    .on_drag(dragged, |dragged, grab, _, cx| {
                        let preview = DragPreview::start(dragged, grab, cx);
                        cx.new(|_| preview)
                    })
                    .into_any_element()
            } else {
                base_row.into_any_element()
            }
        }
    }
}

/// 将大整数格式化为带千位分隔符的字符串（例如 `428,120`）。
pub(super) fn format_count(n: usize) -> String {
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
pub(super) fn format_modified_short(time: SystemTime, utc_offset: i64) -> String {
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
