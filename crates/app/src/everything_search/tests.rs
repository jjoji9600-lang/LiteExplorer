// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! `everything_search` 单元测试（含前序回归测试与 SP-4/SP-6 新增测试）。

use std::path::PathBuf;

use arke_core::index::IndexHit;
use arke_core::index_query::{Clock, Kind, Query};
use rust_i18n::t;

use super::rows::{DisplayRow, build_display_rows, step_selectable_row};
use super::{SYNTAX_EXAMPLES, compose_query};

/// 浮层在 `everything_search.rs` 中引用的全部原 locale key（含 `tn!` 的单复数两种形式）。
const OVERLAY_KEYS: [&str; 30] = [
    "everything.title",
    "everything.placeholder",
    "everything.examples_heading",
    "everything.example.recent_docs",
    "everything.example.image_or",
    "everything.example.downloads_exclude_tmp_dir",
    "everything.example.regex_prefix",
    "everything.filter.all",
    "everything.filter.files",
    "everything.filter.folders",
    "everything.filter.regex",
    "everything.view_all_in_tab",
    "everything.error.invalid_regex",
    "everything.state.searching",
    "everything.state.building",
    "everything.state.disabled",
    "everything.state.no_results",
    "everything.index.indexed_one",
    "everything.index.indexed_other",
    "everything.index.indexed_updating_one",
    "everything.index.indexed_updating_other",
    "everything.index.building_count_one",
    "everything.index.building_count_other",
    "everything.index.preparing",
    "everything.index.disabled",
    "everything.footer.searching",
    "everything.footer.hits_one",
    "everything.footer.hits_other",
    "everything.footer.live",
    "everything.shortcuts",
];

/// SP-4/SP-6 新增的 7 个 locale key。
const NEW_OVERLAY_KEYS: [&str; 7] = [
    "everything.enable_index",
    "everything.similar_heading",
    "everything.sort.match",
    "everything.sort.newest",
    "everything.sort.largest",
    "everything.quick_look",
    "cmd.global_everything_search",
];

/// 固定时钟，示例语义测试不依赖真实系统时间。
fn fixed_clock() -> Clock {
    Clock {
        now: 1_790_000_000,
        utc_offset: 0,
    }
}

fn hit(path: &str) -> IndexHit {
    IndexHit::new(PathBuf::from(path), false, 10, None, Vec::new(), 1)
}

/// AUD-07-AC2：把速查示例常量绑定到核心查询行为。
/// 第三条 `path:downloads !path:tmp` 必须排除 tmp 目录及其内容，同时保留
/// downloads 路径下其余合规项；名称条件不再误承担“排除目录”的职责。
#[test]
fn downloads_example_excludes_tmp_directory_and_keeps_compliant_items() {
    let (command, _) = SYNTAX_EXAMPLES[2];
    assert_eq!(command, "path:downloads !path:tmp");

    let parsed = Query::parse(command, fixed_clock());
    assert!(!parsed.regex_invalid);
    assert!(parsed.needs_path_check());
    assert_eq!(parsed.path_terms, ["downloads"]);
    assert_eq!(parsed.exclude_paths, ["tmp"]);
    assert!(
        parsed.exclude_terms.is_empty(),
        "!path:tmp 不应退化成按名称排除的 !tmp"
    );

    for path in [
        r"C:\downloads\report.pdf",
        r"C:\downloads\notes.txt",
        r"C:\downloads\reports\2026\summary.docx",
        "C:/DOWNLOADS/Report.PDF",
    ] {
        assert!(parsed.accepts_path(path), "应保留合规项 {path}");
    }
    for path in [
        r"C:\downloads\tmp",
        r"C:\downloads\tmp\report.pdf",
        r"C:\downloads\tmp\nested\deep.bin",
        "C:/DOWNLOADS/TMP/Report.PDF",
    ] {
        assert!(!parsed.accepts_path(path), "应排除 tmp 目录及其内容 {path}");
    }
    assert!(parsed.accepts("report.pdf", false, 10, 1));
    assert!(parsed.accepts("notes.txt", false, 10, 1));
    assert!(!parsed.accepts_path(r"C:\archive\report.pdf"));

    let old = Query::parse("path:downloads !tmp", fixed_clock());
    assert!(old.accepts_path(r"C:\downloads\tmp\report.pdf"));
    assert!(!old.accepts("tmp_notes.txt", false, 10, 1));
}

/// AUD-07-AC1：第三条示例的说明来自 locale，17 种语言都明确提到 tmp，
/// 且不再是旧的含糊“指定路径并排除 tmp”。
#[test]
fn downloads_example_description_is_localized_and_names_tmp_directory() {
    let (command, describe) = SYNTAX_EXAMPLES[2];
    let localized = describe();
    assert!(!localized.trim().is_empty());
    assert!(localized.to_lowercase().contains("tmp"), "{localized}");
    assert_ne!(localized, command, "说明不应直接复用命令文本");

    let languages: Vec<&str> = arke_lang::codes().collect();
    assert!(
        languages.len() >= 17,
        "语言列表异常：{} 种",
        languages.len()
    );
    for locale in languages {
        for (cmd, desc_key) in [
            ("ext:pdf;docx dm:7d", "everything.example.recent_docs"),
            ("*.png | *.jpg", "everything.example.image_or"),
            (command, "everything.example.downloads_exclude_tmp_dir"),
            (r"regex:^2026.*", "everything.example.regex_prefix"),
        ] {
            let text = t!(desc_key, locale = locale).into_owned();
            assert!(!text.trim().is_empty(), "{locale} {desc_key} 为空");
            assert_ne!(text, cmd, "{locale} {desc_key} 不应只是命令文本");
        }
        let text = t!(
            "everything.example.downloads_exclude_tmp_dir",
            locale = locale
        )
        .into_owned();
        assert!(text.to_lowercase().contains("tmp"), "{locale}: {text}");
        assert!(
            !text.contains("指定路径并排除 tmp"),
            "{locale} 仍是旧含糊说明：{text}"
        );
    }
    assert_eq!(
        t!(
            "everything.example.downloads_exclude_tmp_dir",
            locale = "zh-CN"
        ),
        "指定 downloads 路径并排除 tmp 目录及其内容"
    );
    assert_eq!(
        t!(
            "everything.example.downloads_exclude_tmp_dir",
            locale = "en"
        ),
        "Only the downloads path, excluding the tmp folder and its contents"
    );
}

/// AUD-04：底栏的状态模板经 tn!/t! 取值并正确代入计数、耗时与 index。
#[test]
fn footer_and_index_templates_fill_placeholders() {
    assert_eq!(
        tn!("everything.index.indexed", 1, locale = "en").into_owned(),
        "Indexed 1 item"
    );
    assert_eq!(
        tn!("everything.index.indexed", 1234, locale = "en").into_owned(),
        "Indexed 1,234 items"
    );
    assert_eq!(
        tn!("everything.index.indexed", 1234, locale = "zh-CN").into_owned(),
        "已索引 1,234 项"
    );
    assert_eq!(
        tn!(
            "everything.index.indexed_updating",
            1,
            updating = "3",
            locale = "en"
        )
        .into_owned(),
        "Indexed 1 item (3 updating)"
    );
    assert_eq!(
        tn!(
            "everything.index.indexed_updating",
            2,
            updating = "3",
            locale = "en"
        )
        .into_owned(),
        "Indexed 2 items (3 updating)"
    );
    assert_eq!(
        tn!("everything.index.building_count", 1, locale = "en").into_owned(),
        "Building the full-disk index: 1 item"
    );
    assert_eq!(
        tn!("everything.index.building_count", 2, locale = "zh-CN").into_owned(),
        "正在建立全盘索引：2 项"
    );

    let index = tn!("everything.index.indexed", 1, locale = "en").into_owned();
    assert_eq!(
        tn!(
            "everything.footer.hits",
            1,
            shown = "1",
            ms = 7u64,
            index = index.as_str(),
            locale = "en"
        )
        .into_owned(),
        "1 match · 7 ms · Indexed 1 item"
    );
    assert_eq!(
        tn!(
            "everything.footer.hits",
            100,
            shown = "100+",
            ms = 12u64,
            index = index.as_str(),
            locale = "en"
        )
        .into_owned(),
        "100+ matches · 12 ms · Indexed 1 item"
    );
    assert_eq!(
        t!(
            "everything.footer.searching",
            index = index.as_str(),
            locale = "en"
        )
        .into_owned(),
        "Searching... · Indexed 1 item"
    );
    assert_eq!(
        t!("everything.footer.live", locale = "zh-CN").into_owned(),
        " · USN 实时"
    );
    assert_eq!(
        t!("everything.footer.live", locale = "en").into_owned(),
        " · USN live"
    );
}

/// AUD-04-AC2：overlay 使用的每个 key 在全部 17 种语言都有非空值，
/// 且 zh-CN 的主要界面文案保持原有表达。
#[test]
fn overlay_keys_exist_in_every_locale_and_zh_cn_keeps_its_wording() {
    let languages: Vec<&str> = arke_lang::codes().collect();
    for &locale in &languages {
        for &key in &OVERLAY_KEYS {
            let text = rust_i18n::t!(key, locale = locale).into_owned();
            assert!(!text.trim().is_empty(), "{locale} {key} 为空");
        }
    }
    let zh = |key: &str| rust_i18n::t!(key, locale = "zh-CN").into_owned();
    assert_eq!(zh("everything.title"), "极速全盘搜索 (Everything)");
    assert_eq!(
        zh("everything.placeholder"),
        "极速全盘搜索：支持 ext: · size: · dm: · path: · regex: · !排除 · |或"
    );
    assert_eq!(zh("everything.filter.all"), "全部");
    assert_eq!(zh("everything.filter.files"), "文件");
    assert_eq!(zh("everything.filter.folders"), "文件夹");
    assert_eq!(zh("everything.filter.regex"), ".* 正则");
    assert_eq!(zh("everything.view_all_in_tab"), "在标签页查看全部 (Tab)");
    assert_eq!(
        zh("everything.examples_heading"),
        "Everything 语法速查（点击示例立即试用）"
    );
    assert_eq!(zh("everything.example.recent_docs"), "近 7 天的文档");
    assert_eq!(zh("everything.example.image_or"), "图片多后缀或逻辑");
    assert_eq!(zh("everything.example.regex_prefix"), "正则匹配 2026 开头");
    assert_eq!(
        zh("everything.error.invalid_regex"),
        "正则表达式格式尚未完成或无效，请检查括号与转义字符。"
    );
    assert_eq!(zh("everything.state.searching"), "正在检索全盘索引...");
    assert_eq!(
        zh("everything.state.building"),
        "正在建立全盘索引，完成后将自动展示匹配结果..."
    );
    assert_eq!(
        zh("everything.state.disabled"),
        "全盘索引尚未启用，请前往「设置 › 搜索」开启。"
    );
    assert_eq!(
        zh("everything.state.no_results"),
        "没有找到匹配的文件或文件夹，试试放宽条件或使用通配符。"
    );
    assert_eq!(zh("everything.index.preparing"), "全盘索引准备中...");
    assert_eq!(zh("everything.index.disabled"), "索引未开启");
    assert_eq!(
        zh("everything.shortcuts"),
        "Enter 打开 · Ctrl+Enter 定位 · Shift+Enter 分屏 · Ctrl+Shift+C 复制路径 · Esc 关闭"
    );
}

/// SP-4：`regex_mode` 只包裹普通名称词，保留 `ext:` / `path:` / `file:` 等过滤器 token；
/// `file:` / `folder:` 去重按完整大小写不敏感 token 匹配。
#[test]
fn compose_query_preserves_filters_in_regex_mode() {
    assert_eq!(
        compose_query("ext:pdf ^2026", None, true),
        "ext:pdf regex:^2026"
    );
    assert_eq!(
        compose_query("path:docs report 2026", None, true),
        "path:docs regex:\"report 2026\""
    );
    assert_eq!(
        compose_query("FILE: report", Some(Kind::File), false),
        "FILE: report"
    );
    assert_eq!(
        compose_query("my_file: foo", Some(Kind::File), false),
        "file: my_file: foo"
    );
    assert_eq!(
        compose_query("ext:pdf", None, true),
        "ext:pdf",
        "只有过滤器没有名称词时不应产生空 regex:"
    );
}

/// SP-4 H-02：精确与相似结果同时存在时插入分割行，键盘导航自动跳过分割行；
/// 仅有一类结果时不插入多余分割行。
#[test]
fn display_rows_separate_exact_and_similar_and_skip_divider_navigation() {
    let (rows, count) =
        build_display_rows(vec![hit(r"C:\a.txt")], Some(vec![hit(r"C:\b.txt")]), 100, 0);
    assert_eq!(count, 2);
    assert_eq!(rows.len(), 3);
    assert!(matches!(rows[0], DisplayRow::Hit(_)));
    assert!(matches!(rows[1], DisplayRow::SimilarDivider));
    assert!(matches!(rows[2], DisplayRow::Hit(_)));
    assert_eq!(step_selectable_row(&rows, 0, 1), Some(2));
    assert_eq!(step_selectable_row(&rows, 2, -1), Some(0));

    let (exact_only, exact_count) = build_display_rows(vec![hit(r"C:\a.txt")], None, 100, 0);
    assert_eq!(exact_count, 1);
    assert_eq!(exact_only.len(), 1);

    let (similar_only, sim_count) =
        build_display_rows(Vec::new(), Some(vec![hit(r"C:\b.txt")]), 100, 0);
    assert_eq!(sim_count, 1);
    assert_eq!(similar_only.len(), 1);
}

/// SP-6：新增 7 个 locale key 在全部 17 种语言中均存在且非空。
#[test]
fn new_overlay_locale_keys_exist_in_all_17_languages() {
    let languages: Vec<&str> = arke_lang::codes().collect();
    assert!(languages.len() >= 17);
    for &locale in &languages {
        for &key in &NEW_OVERLAY_KEYS {
            let text = rust_i18n::t!(key, locale = locale).into_owned();
            assert!(!text.trim().is_empty(), "{locale} {key} 为空");
        }
    }
}
