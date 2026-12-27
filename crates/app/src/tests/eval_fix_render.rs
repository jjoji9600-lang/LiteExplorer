// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.
// t10（修复轮测试先行）：真实 headless GPUI 渲染证据，不改业务源码或弱化既有断言。
//
// 这些测试走真实 Workspace / EverythingSearch / SettingsPanel 的渲染路径，再通过 AccessKit
// 暴露给屏幕阅读器的实际节点文字断言；不是只检查 locale key 是否存在或源码 grep。
// - AUD-04：en 六态（空、命中、无结果、非法正则、未安装索引服务/关闭分支、构建中）无简体中文，
//   主要标签/状态为 en 文案；zh-CN 空态代表标签不退化。
// - P1-2-AC4：zh-CN 与 en 下实际渲染的 设置›搜索 服务说明/升级提示、接管设置、
//   工作区菜单 workspaces.open_first、卸载标题显示 LiteExplorer。

use super::*;

use std::borrow::Cow;
use std::time::Duration;

use gpui::{
    Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, Hsla, LineLayout,
    NoopTextSystem, Pixels, PlatformTextSystem, RenderGlyphParams, Size, TextRenderingMode,
    VisualTestContext,
};
use parking_lot::Mutex;

use crate::global_search::{GlobalSearch, Roots};
use crate::settings::{SettingsStore, TabLayout};
use crate::tests::screen::{self, Node, Screen};

const LIGHTNESS_WAIT: Duration = Duration::from_secs(20);
/// `rust_i18n::set_locale` is process-wide; keep these bilingual checks from changing language
/// under each other while the test harness schedules them on parallel threads.
static LOCALE_TEST_LOCK: Mutex<()> = Mutex::new(());

fn lock_locale() -> parking_lot::MutexGuard<'static, ()> {
    LOCALE_TEST_LOCK.lock()
}

/// Test-only `PlatformTextSystem` that records every line the real render pipeline actually lays
/// out. It delegates shaping to GPUI's `NoopTextSystem` like every other arke-app test context, so
/// this is the rendered element tree's text, not a lookup of locale keys or source files.
struct RecordingText {
    inner: NoopTextSystem,
    lines: Mutex<Vec<String>>,
}

impl RecordingText {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: NoopTextSystem::new(),
            lines: Mutex::new(Vec::new()),
        })
    }

    /// Takes the lines laid out since the previous call (draw cache may avoid repeating others).
    fn take(&self) -> Vec<String> {
        self.lines
            .lock()
            .drain(..)
            .filter(|s| !s.trim().is_empty())
            .collect()
    }
}

impl PlatformTextSystem for RecordingText {
    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> gpui::Result<()> {
        self.inner.add_fonts(fonts)
    }

    fn all_font_names(&self) -> Vec<String> {
        self.inner.all_font_names()
    }

    fn font_id(&self, descriptor: &Font) -> gpui::Result<FontId> {
        self.inner.font_id(descriptor)
    }

    fn font_metrics(&self, font_id: FontId) -> FontMetrics {
        self.inner.font_metrics(font_id)
    }

    fn typographic_bounds(&self, font_id: FontId, glyph_id: GlyphId) -> gpui::Result<Bounds<f32>> {
        self.inner.typographic_bounds(font_id, glyph_id)
    }

    fn advance(&self, font_id: FontId, glyph_id: GlyphId) -> gpui::Result<Size<f32>> {
        self.inner.advance(font_id, glyph_id)
    }

    fn glyph_for_char(&self, font_id: FontId, ch: char) -> Option<GlyphId> {
        self.inner.glyph_for_char(font_id, ch)
    }

    fn glyph_raster_bounds(
        &self,
        params: &RenderGlyphParams,
    ) -> gpui::Result<Bounds<DevicePixels>> {
        self.inner.glyph_raster_bounds(params)
    }

    fn rasterize_glyph(
        &self,
        params: &RenderGlyphParams,
        raster_bounds: Bounds<DevicePixels>,
    ) -> gpui::Result<(Size<DevicePixels>, Vec<u8>)> {
        self.inner.rasterize_glyph(params, raster_bounds)
    }

    fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        self.lines.lock().push(text.to_owned());
        self.inner.layout_line(text, font_size, runs)
    }

    fn recommended_rendering_mode(&self, font_id: FontId, font_size: Pixels) -> TextRenderingMode {
        self.inner.recommended_rendering_mode(font_id, font_size)
    }

    fn set_locale(&self, locale: Option<&str>) -> gpui::Result<bool> {
        self.inner.set_locale(locale)
    }

    fn glyph_dilation_for_color(&self, color: Hsla) -> u8 {
        self.inner.glyph_dilation_for_color(color)
    }
}

/// Runs a rendering test in a real `TestAppContext` whose text system records all laid-out lines.
fn run_recording(
    test: impl FnOnce(&mut TestAppContext, &Arc<RecordingText>) + std::panic::UnwindSafe + 'static,
) {
    gpui::run_test_once(
        0,
        Box::new(move |dispatcher| {
            let recorder = RecordingText::new();
            let text_system: Arc<dyn PlatformTextSystem> = <Arc<RecordingText>>::clone(&recorder);
            let mut cx = TestAppContext::build_with_text_system(
                dispatcher,
                Some("eval_fix_render"),
                text_system,
            );
            test(&mut cx, &recorder);
            cx.quit();
        }),
    );
}

/// Whether text contains a CJK UI character (same ranges as source_checks).
fn has_cjk(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c as u32, 0x3000..=0x9FFF | 0xFF00..=0xFFEF))
}

/// All non-empty readable words the accessibility tree exposes for a node and its subtree.
fn subtree_text(node: &Node<'_>, out: &mut Vec<String>) {
    for text in [node.label(), node.value(), node.description()] {
        let text = text.trim();
        if !text.is_empty() && !out.iter().any(|seen| seen == text) {
            out.push(text.to_owned());
        }
    }
    for child in node.children() {
        subtree_text(&child, out);
    }
}

fn all_rendered_text(cx: &mut VisualTestContext) -> String {
    let screen = Screen::read(cx);
    let mut out = Vec::new();
    for node in screen.nodes() {
        subtree_text(&node, &mut out);
    }
    out.join("\n")
}

/// Everything the real element tree laid out since the previous frame. `refresh` drives real
/// prepaint/paint, so these are painted strings from `PlatformTextSystem::layout_line`, not
/// locale lookups.
fn take_overlay_lines(cx: &mut VisualTestContext, recorder: &RecordingText) -> Vec<String> {
    refresh(cx);
    recorder.take()
}

/// en 界面：断言六态要求的主要标签/状态/底栏英文实际文案都被渲染管线排版过，且没有 CJK 字。
fn assert_overlay_english(
    texts: &[String],
    state: &str,
    expected: &[String],
    extra_needles: &[&str],
) -> String {
    let blob = texts.join("\n");
    let cjk: Vec<&String> = texts.iter().filter(|t| has_cjk(t)).collect();
    let missing: Vec<&String> = expected
        .iter()
        .filter(|t| !blob.contains(t.as_str()))
        .collect();
    let missing_extra: Vec<&&str> = extra_needles
        .iter()
        .filter(|t| !blob.contains(**t))
        .collect();
    assert!(
        cjk.is_empty() && missing.is_empty() && missing_extra.is_empty(),
        "en overlay [{state}] failed actual rendered-text check:\n  CJK lines laid out by the renderer ({}/{})={cjk:?}\n  missing localized strings={missing:?}\n  missing English markers={missing_extra:?}\n  lines laid out since overlay opened={texts:#?}",
        cjk.len(),
        texts.len()
    );
    blob
}

fn owned_t(key: &str) -> String {
    t!(key).into_owned()
}

/// The dialog's accessible name is not drawn as a text line; assert it separately in the real
/// AccessKit tree. Painted labels/status/footer are asserted from `RecordingText` above.
fn assert_overlay_dialog_name(cx: &mut VisualTestContext, expected: &str) {
    screen::connect(cx);
    let screen = Screen::read(cx);
    let root = screen
        .nodes()
        .find(|n| n.made_as("everything-search"))
        .expect("everything-search Dialog in the accessibility tree after Ctrl+E");
    assert_eq!(
        root.label(),
        expected,
        "everything-search Dialog accessible title"
    );
}

fn file(name: &str, size: u64) -> Entry {
    Entry::new(name, EntryKind::File, size, None, 0)
}

fn dir(name: &str) -> Entry {
    Entry::new(name, EntryKind::Dir, 0, None, 0)
}

fn index_fixture() -> Arc<FakeFs> {
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\", vec![dir("work"), dir("files")]);
    fs.insert_dir(
        r"C:\files",
        vec![
            file("quarterly_report.txt", 128),
            file("design_notes.md", 64),
        ],
    );
    fs.insert_dir(r"C:\work", vec![file("alpha.txt", 12)]);
    fs
}

fn refresh(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

/// Wait until the local FakeFs index is built so hit/no-result states are deterministic.
fn wait_built(cx: &mut VisualTestContext) {
    let deadline = std::time::Instant::now() + LIGHTNESS_WAIT;
    loop {
        let built = cx.update(|_, cx| {
            GlobalSearch::local_service(cx)
                .is_some_and(|s| s.status().count.is_some() && s.status().scanning.is_none())
        });
        if built {
            cx.run_until_parked();
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "FakeFs full-disk index did not build"
        );
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Starts a real Workspace and installs a fresh GlobalSearch over `fs`.
fn workspace_with_global(
    cx: &mut TestAppContext,
    fs: Arc<FakeFs>,
    enabled: bool,
) -> (Entity<Workspace>, &mut VisualTestContext) {
    let shell = Arc::new(FakeShell::default());
    let (ws, cx) = setup_workspace_with(cx, Arc::clone(&fs), Arc::clone(&shell), r"C:\work");
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &view, "load", loaded(r"C:\work"));
    cx.update(|_, cx| {
        SettingsStore::global(cx).update(cx, |s, cx| s.update(|st| st.global_search = enabled, cx));
        GlobalSearch::init(
            Arc::clone(&fs) as Arc<dyn arke_core::Fs>,
            shell as Arc<dyn crate::shell::Shell>,
            Roots::Fixed(vec![PathBuf::from(r"C:\")]),
            None,
            cx,
        );
    });
    (ws, cx)
}

/// Real empty → hit → no result → invalid regex → building states in one running Workspace overlay.
/// Collects until the renderer actually lays out one of the accepted state texts.
fn collect_until(
    cx: &mut VisualTestContext,
    recorder: &RecordingText,
    what: &str,
    ready: impl Fn(&str) -> bool,
) -> Vec<String> {
    let deadline = std::time::Instant::now() + LIGHTNESS_WAIT;
    let mut since = Vec::new();
    loop {
        cx.run_until_parked();
        since.extend(take_overlay_lines(cx, recorder));
        if ready(&since.join("\n")) {
            return since;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for renderer to lay out: {what}; since={since:#?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn eval_fix_overlay_en_empty_hit_no_result_invalid_building_recorded_render() {
    let _locale = lock_locale();
    run_recording(|cx: &mut TestAppContext, recorder: &Arc<RecordingText>| {
        rust_i18n::set_locale("en");
        let fs = index_fixture();
        let (_ws, cx) = workspace_with_global(cx, fs, true);
        wait_built(cx);
        cx.simulate_resize(gpui::size(gpui::px(1360.), gpui::px(900.)));
        refresh(cx);
        recorder.take(); // discard the workspace frame before opening Ctrl+E

        // 1) Empty query: title, placeholder, syntax guide heading, four examples and filter chips.
        cx.dispatch_action(crate::workspace::OpenEverythingSearch);
        cx.run_until_parked();
        assert_overlay_dialog_name(cx, &owned_t("everything.title"));
        let empty = collect_until(cx, recorder, "empty overlay", |b| {
            b.contains(&owned_t("everything.examples_heading"))
        });
        let empty_expected = vec![
            owned_t("everything.placeholder"),
            owned_t("everything.examples_heading"),
            owned_t("everything.example.recent_docs"),
            owned_t("everything.example.image_or"),
            owned_t("everything.example.downloads_exclude_tmp_dir"),
            owned_t("everything.example.regex_prefix"),
            owned_t("everything.filter.all"),
            owned_t("everything.filter.files"),
            owned_t("everything.filter.folders"),
            owned_t("everything.filter.regex"),
        ];
        let _ = assert_overlay_english(&empty, "empty", &empty_expected, &["Everything syntax"]);

        // 2) Normal hit: FakeFs has quarterly_report.txt; real async query fills the list/footer.
        cx.simulate_input("quarterly");
        let hit = collect_until(cx, recorder, "hit file row", |b| {
            b.contains("quarterly_report.txt")
        });
        let hit_expected = vec![owned_t("everything.view_all_in_tab")];
        let _ = assert_overlay_english(
            &hit,
            "hit",
            &hit_expected,
            &["quarterly_report.txt", "1 match", "Indexed"],
        );

        // 3) No results: replace the query with one no fixture name can match.
        cx.simulate_keystrokes("ctrl-a");
        cx.simulate_input("zzzz_no_such_fixture_987654");
        let no_results_expected = owned_t("everything.state.no_results");
        let nr_ready = no_results_expected.clone();
        let no_results = collect_until(cx, recorder, "no results", move |b| {
            // 修复前兼容等待硬编码中文完成，再由此后的英文断言明确判红。
            b.contains(&nr_ready) || b.contains("没有找到匹配的文件或文件夹")
        });
        let _ = assert_overlay_english(
            &no_results,
            "no results",
            std::slice::from_ref(&no_results_expected),
            &["No matching"],
        );

        // 4) Invalid regex: immediate parse error, no stale hit message.
        cx.simulate_keystrokes("ctrl-a");
        cx.simulate_input("regex:(");
        let invalid_expected = owned_t("everything.error.invalid_regex");
        let invalid_ready = invalid_expected.clone();
        let invalid = collect_until(cx, recorder, "invalid regex", move |b| {
            b.contains(&invalid_ready) || b.contains("正则表达式格式尚未完成或无效")
        });
        let _ = assert_overlay_english(
            &invalid,
            "invalid regex",
            std::slice::from_ref(&invalid_expected),
            &["regular expression"],
        );

        // 5) Building: install the same state the real index service publishes during first scan.
        //    The built FakeFs service is deterministic; status is injected to avoid an index-speed
        //    race. This exercises the real view/render branch and its localized strings.
        cx.simulate_keystrokes("ctrl-a");
        cx.simulate_input("needle");
        cx.update(|_, cx| {
            let global = GlobalSearch::global(cx).expect("global search installed");
            global.update(cx, |g, cx| {
                g.status = arke_core::index_service::IndexStatus {
                    count: None,
                    scanning: Some(4321),
                    live: false,
                    waiting: false,
                    partial: false,
                };
                cx.notify();
            });
            cx.refresh_windows();
        });
        let building_expected = owned_t("everything.state.building");
        let building_ready = building_expected.clone();
        let building = collect_until(cx, recorder, "building", move |b| {
            b.contains(&building_ready) || b.contains("正在建立全盘索引，完成后将自动展示匹配结果")
        });
        let _ = assert_overlay_english(
            &building,
            "building",
            std::slice::from_ref(&building_expected),
            &["Building the full-disk index"],
        );
        rust_i18n::set_locale("en");
    });
}

/// Index-service unavailable/disabled branch: no GlobalSearch entity is installed in this window.
/// The real overlay must lay out the localized disabled state/footer, not hard-coded Chinese.
/// H-01 (settings off after an entity exists) is intentionally not changed by this repair round.
#[test]
fn eval_fix_overlay_en_index_unavailable_disabled_branch_recorded_render() {
    let _locale = lock_locale();
    run_recording(|cx: &mut TestAppContext, recorder: &Arc<RecordingText>| {
        rust_i18n::set_locale("en");
        let fs = index_fixture();
        let (_ws, cx) = setup_workspace_with(
            cx,
            Arc::clone(&fs),
            Arc::new(FakeShell::default()),
            r"C:\work",
        );
        cx.simulate_resize(gpui::size(gpui::px(1360.), gpui::px(900.)));
        refresh(cx);
        recorder.take();
        cx.dispatch_action(crate::workspace::OpenEverythingSearch);
        cx.run_until_parked();
        assert_overlay_dialog_name(cx, &owned_t("everything.title"));
        let mut painted = take_overlay_lines(cx, recorder);
        cx.simulate_input("anything");
        let disabled_ready = owned_t("everything.state.disabled");
        let since = collect_until(cx, recorder, "disabled state", move |b| {
            b.contains(&disabled_ready) || b.contains("全盘索引尚未启用")
        });
        painted.extend(since);
        let expected = vec![
            owned_t("everything.filter.all"),
            owned_t("everything.filter.files"),
            owned_t("everything.filter.folders"),
            owned_t("everything.filter.regex"),
            owned_t("everything.state.disabled"),
            owned_t("everything.index.disabled"),
        ];
        let _ = assert_overlay_english(
            &painted,
            "index unavailable/disabled",
            &expected,
            &["not enabled", "Indexing is off"],
        );
        rust_i18n::set_locale("en");
    });
}

/// zh-CN control: the new localization must keep Simplified Chinese for representative painted
/// labels, including the corrected third example description. Actual layout text, not key lookup.
#[test]
fn eval_fix_overlay_zh_cn_examples_and_chips_do_not_degrade_recorded_render() {
    let _locale = lock_locale();
    run_recording(|cx: &mut TestAppContext, recorder: &Arc<RecordingText>| {
        rust_i18n::set_locale("en");
        let fs = index_fixture();
        let (_ws, cx) = workspace_with_global(cx, fs, true);
        cx.simulate_resize(gpui::size(gpui::px(1360.), gpui::px(900.)));
        rust_i18n::set_locale("zh-CN");
        refresh(cx);
        recorder.take();
        cx.dispatch_action(crate::workspace::OpenEverythingSearch);
        cx.run_until_parked();
        assert_overlay_dialog_name(cx, &owned_t("everything.title"));
        let mut texts = take_overlay_lines(cx, recorder);
        let deadline = std::time::Instant::now() + LIGHTNESS_WAIT;
        while !texts
            .join("\n")
            .contains(&owned_t("everything.examples_heading"))
        {
            assert!(
                std::time::Instant::now() < deadline,
                "zh-CN overlay did not lay out: {texts:#?}"
            );
            texts.extend(take_overlay_lines(cx, recorder));
            std::thread::sleep(Duration::from_millis(10));
        }
        let blob = texts.join("\n");
        let expected = vec![
            owned_t("everything.placeholder"),
            owned_t("everything.examples_heading"),
            owned_t("everything.example.recent_docs"),
            owned_t("everything.example.image_or"),
            owned_t("everything.example.downloads_exclude_tmp_dir"),
            owned_t("everything.example.regex_prefix"),
            owned_t("everything.filter.all"),
            owned_t("everything.filter.files"),
            owned_t("everything.filter.folders"),
            owned_t("everything.filter.regex"),
        ];
        rust_i18n::set_locale("en");
        let missing: Vec<&String> = expected
            .iter()
            .filter(|s| !blob.contains(s.as_str()))
            .collect();
        assert!(
            missing.is_empty() && blob.contains("目录") && has_cjk(&blob),
            "zh-CN overlay labels degraded after localization:\n  missing={missing:?}\n  expected={expected:#?}\n  actual painted lines={texts:#?}"
        );
        let _ = cx;
    });
}

/// P1-2-AC4 representative Settings surfaces in both zh-CN and en, read from actual rendered tree.
#[gpui::test]
fn eval_fix_brand_settings_surfaces_bilingual(cx: &mut TestAppContext) {
    let _locale = lock_locale();
    rust_i18n::set_locale("en");
    let fs = index_fixture();
    let (_ws, cx) = workspace_with_global(cx, fs, true);
    cx.simulate_resize(gpui::size(gpui::px(1500.), gpui::px(2200.)));
    cx.dispatch_action(crate::workspace::OpenSettings);
    cx.run_until_parked();
    let mut issues: Vec<String> = Vec::new();
    for locale in ["en", "zh-CN"] {
        rust_i18n::set_locale(locale);
        refresh(cx);

        // Settings › Search: normal service description, then outdated-service upgrade hint.
        settings_category(cx, &owned_t("settings.search"));
        refresh(cx);
        cx.update(|_, cx| {
            let global = GlobalSearch::global(cx).expect("global search");
            global.update(cx, |g, cx| {
                g.service_installed = Some(true);
                g.service_outdated = None;
                cx.notify();
            });
            cx.refresh_windows();
        });
        refresh(cx);
        let search_text = all_rendered_text(cx);
        let service_desc = owned_t("settings.service_desc");
        if !service_desc.contains("LiteExplorer") {
            issues.push(format!(
                "[{locale}] settings.service_desc still lacks LiteExplorer: {service_desc:?}"
            ));
        }
        if !search_text.contains(&service_desc) {
            issues.push(format!(
                "[{locale}] rendered Settings›Search lacks actual description {service_desc:?}"
            ));
        }
        cx.update(|_, cx| {
            let global = GlobalSearch::global(cx).expect("global search");
            global.update(cx, |g, cx| {
                g.service_installed = Some(true);
                g.service_outdated = Some("0.5.2".to_owned());
                cx.notify();
            });
            cx.refresh_windows();
        });
        refresh(cx);
        let outdated_text = all_rendered_text(cx);
        let service_outdated = owned_t("settings.service_outdated");
        if !service_outdated.contains("LiteExplorer") {
            issues.push(format!("[{locale}] settings.service_outdated still lacks LiteExplorer: {service_outdated:?}"));
        }
        if !outdated_text.contains(&service_outdated) {
            issues.push(format!("[{locale}] rendered Settings›Search lacks actual outdated hint {service_outdated:?}"));
        }

        // Settings › Integration: "Open folders in LiteExplorer" takeover setting.
        settings_category(cx, &owned_t("settings.page_integration"));
        refresh(cx);
        let takeover = owned_t("settings.takeover");
        let integration_text = all_rendered_text(cx);
        if !takeover.contains("LiteExplorer") {
            issues.push(format!(
                "[{locale}] settings.takeover still lacks LiteExplorer: {takeover:?}"
            ));
        }
        if !integration_text.contains(&takeover) {
            issues.push(format!(
                "[{locale}] rendered Integration page lacks takeover label {takeover:?}"
            ));
        }

        // Settings › About: uninstall card title (Windows-only UI).
        settings_category(cx, &owned_t("settings.about"));
        refresh(cx);
        let uninstall = owned_t("uninstall.title");
        let about_text = all_rendered_text(cx);
        if !uninstall.contains("LiteExplorer") {
            issues.push(format!(
                "[{locale}] uninstall.title still lacks LiteExplorer: {uninstall:?}"
            ));
        }
        if !about_text.contains(&uninstall) {
            issues.push(format!(
                "[{locale}] rendered About page lacks uninstall title {uninstall:?}"
            ));
        }
    }
    rust_i18n::set_locale("en");
    assert!(
        issues.is_empty(),
        "representative settings surfaces failed:\n{}",
        issues.join("\n")
    );
}

/// P1-2-AC4 representative workspace-start prompt `workspaces.open_first`: open the real workspace
/// foot menu (popup window) after saving a workspace, in both locales, and read its actual rows.
#[gpui::test]
fn eval_fix_brand_workspace_open_first_menu_bilingual(cx: &mut TestAppContext) {
    let _locale = lock_locale();
    rust_i18n::set_locale("en");
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\w", vec![file("alpha.txt", 12)]);
    let (_ws, cx) =
        setup_workspace_with(cx, Arc::clone(&fs), Arc::new(FakeShell::default()), r"C:\w");
    cx.simulate_resize(gpui::size(gpui::px(1300.), gpui::px(800.)));
    cx.update(|_, cx| {
        SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(|st| st.tab_layout = TabLayout::Vertical, cx);
        });
    });
    refresh(cx);
    screen::connect(cx);
    super::tabs::save_workspace(cx, "Work");
    refresh(cx);
    let mut issues: Vec<String> = Vec::new();
    for locale in ["en", "zh-CN"] {
        rust_i18n::set_locale(locale);
        refresh(cx);
        super::side_menus::right_click(cx, "foot-workspace Work");
        let labels = super::side_menus::labels(cx).unwrap_or_default();
        let expected = owned_t("workspaces.open_first");
        if !expected.contains("LiteExplorer") {
            issues.push(format!(
                "[{locale}] workspaces.open_first still lacks LiteExplorer: {expected:?}"
            ));
        }
        if !labels.iter().any(|l| l == &expected) {
            issues.push(format!(
                "[{locale}] rendered workspace menu lacks expected row {expected:?}; actual rows={labels:?}"
            ));
        }
        // Close the menu by choosing that row (toggles only which workspace starts first).
        if labels.iter().any(|l| l == &expected) {
            super::side_menus::pick(cx, &expected);
            refresh(cx);
        }
    }
    rust_i18n::set_locale("en");
    assert!(
        issues.is_empty(),
        "workspace open_first menu failed:\n{}",
        issues.join("\n")
    );
}

/// SP-4 H-01：当 `GlobalSearch` 实体已经注册但 `global_search = false` 时，
/// 浮层必须直接展示 disabled 文案与一键开启按钮，绝不误报 Preparing / Building。
#[test]
fn eval_fix_overlay_h01_disabled_entity_shows_disabled_and_enable_button() {
    let _locale = lock_locale();
    run_recording(|cx: &mut TestAppContext, recorder: &Arc<RecordingText>| {
        rust_i18n::set_locale("en");
        let fs = index_fixture();
        let (_ws, cx) = workspace_with_global(cx, fs, false);
        cx.simulate_resize(gpui::size(gpui::px(1360.), gpui::px(900.)));
        refresh(cx);
        recorder.take();

        cx.dispatch_action(crate::workspace::OpenEverythingSearch);
        cx.run_until_parked();
        cx.simulate_input("quarterly");
        let disabled_ready = owned_t("everything.state.disabled");
        let enable_label = owned_t("everything.enable_index");
        let lines = collect_until(cx, recorder, "H-01 disabled overlay", move |b| {
            b.contains(&disabled_ready) || b.contains(&enable_label)
        });
        let blob = lines.join("\n");
        assert!(
            blob.contains(&owned_t("everything.state.disabled")),
            "expected disabled message, got:\n{blob}"
        );
        assert!(
            blob.contains(&owned_t("everything.index.disabled")),
            "expected disabled footer, got:\n{blob}"
        );
        assert!(
            blob.contains(&owned_t("everything.enable_index")),
            "expected enable button, got:\n{blob}"
        );
        assert!(
            !blob.contains("Preparing") && !blob.contains("Building the full-disk index"),
            "H-01 must not misreport preparing/building:\n{blob}"
        );
        rust_i18n::set_locale("en");
    });
}

/// SP-4 H-02 & SP-6：同时有精确与相似命中时显示「相似匹配」分组标题；
/// 点击排序切换（Newest）可正常切换排序维度并重新渲染。
#[test]
fn eval_fix_overlay_h02_similar_divider_and_sort_switch_render() {
    let _locale = lock_locale();
    run_recording(|cx: &mut TestAppContext, recorder: &Arc<RecordingText>| {
        rust_i18n::set_locale("en");
        let fs = FakeFs::new();
        fs.insert_dir(r"C:\", vec![dir("work"), dir("files")]);
        fs.insert_dir(r"C:\work", vec![file("alpha.txt", 12)]);
        fs.insert_dir(
            r"C:\files",
            vec![
                Entry::new("report.txt", EntryKind::File, 10, None, 100),
                Entry::new("r_e_p_o_r_t_fuzzy.txt", EntryKind::File, 500, None, 200),
            ],
        );
        let (_ws, cx) = workspace_with_global(cx, fs, true);
        wait_built(cx);
        cx.simulate_resize(gpui::size(gpui::px(1360.), gpui::px(900.)));
        refresh(cx);
        recorder.take();

        cx.dispatch_action(crate::workspace::OpenEverythingSearch);
        cx.run_until_parked();
        cx.simulate_input("report");
        let heading = owned_t("everything.similar_heading");
        let h_ready = heading.clone();
        let lines = collect_until(cx, recorder, "similar divider", move |b| {
            b.contains(&h_ready)
        });
        let blob = lines.join("\n");
        assert!(blob.contains("report.txt"), "{blob}");
        assert!(blob.contains(&heading), "{blob}");

        // 切换排序为 Newest（非 Match 模式下不再附加相似结果分组，从 2 条变为 1 条）。
        let newest_bounds = cx
            .debug_bounds("ev-sort-newest")
            .expect("ev-sort-newest button drawn");
        recorder.take();
        cx.simulate_click(newest_bounds.center(), gpui::Modifiers::none());
        let sorted = collect_until(cx, recorder, "sorted newest", |b| b.contains("1 match"));
        let sorted_blob = sorted.join("\n");
        assert!(
            !sorted_blob.contains(&heading),
            "non-match sort should not append similar group: {sorted_blob}"
        );
        rust_i18n::set_locale("en");
    });
}

/// SP-6 Quick Look 联动：在浮层命中结果上触发 Ctrl+Space，
/// 浮层关闭且活动窗格打开目标文件的快速预览。
#[gpui::test]
fn eval_fix_overlay_quick_look_opens_from_hit(cx: &mut TestAppContext) {
    let _locale = lock_locale();
    rust_i18n::set_locale("en");
    let fs = index_fixture();
    let (ws, cx) = workspace_with_global(cx, fs, true);
    wait_built(cx);
    cx.simulate_resize(gpui::size(gpui::px(1360.), gpui::px(900.)));
    refresh(cx);

    cx.dispatch_action(crate::workspace::OpenEverythingSearch);
    cx.run_until_parked();
    cx.simulate_input("quarterly");
    let deadline = std::time::Instant::now() + LIGHTNESS_WAIT;
    loop {
        let ready = ws.read_with(cx, |ws, cx| {
            ws.everything
                .as_ref()
                .is_some_and(|(view, _)| view.read(cx).hit_count() > 0)
        });
        if ready {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "hit did not arrive");
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
    }

    cx.simulate_keystrokes("ctrl-space");
    cx.run_until_parked();
    let (overlay_closed, ql_open, preview_path) = ws.read_with(cx, |ws, cx| {
        let view = ws.active_view().read(cx);
        let path = view.preview.read(cx).shown().map(|p| p.path.clone());
        (ws.everything.is_none(), view.quick_look.open, path)
    });
    assert!(overlay_closed, "overlay should close on Quick Look");
    assert!(ql_open, "Quick Look should open on active explorer");
    assert_eq!(
        preview_path,
        Some(PathBuf::from(r"C:\files\quarterly_report.txt"))
    );
}
