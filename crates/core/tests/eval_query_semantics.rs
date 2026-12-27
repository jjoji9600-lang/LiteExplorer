// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.
// 评估用新增测试（t3 测试先行）：Everything 风格查询语义的验收表（AC-05 / PR-11）。
//
// 只使用 arke-core 的公开 API，不修改任何业务源码、既有断言或依赖。
// 期望值来自 01-product-brief.md §4.2 AC-05 与 crates/core/src/index_query.rs 的声明，
// 不是对当前实现行为的记录。任何断言失败都代表候选实现与声明语义不一致。

//! 评估验收测试：Query 解析/过滤语义（AC-05，新增，不改业务代码）。

use arke_core::index_query::{Clock, Query};

/// 固定时钟：不依赖系统时间，日期过滤可重复。
fn clock() -> Clock {
    Clock {
        now: 1_790_000_000,
        utc_offset: 0,
    }
}

fn q(input: &str) -> Query {
    Query::parse(input, clock())
}

// ── C1 既有过滤器仍然可用（继承 PR-03） ───────────────────────────────────

#[test]
fn eval_ac05_c1_existing_filters_remain_effective() {
    let ext = q("ext:pdf;docx report");
    assert!(
        ext.accepts("report.pdf", false, 100, 0),
        "ext:pdf;docx 应接受 .pdf"
    );
    assert!(
        ext.accepts("Report.DOCX", false, 100, 0),
        "扩展名大小写无关"
    );
    assert!(!ext.accepts("report.txt", false, 100, 0));
    assert!(
        !ext.accepts("report.pdf", true, 0, 0),
        "文件夹不满足扩展名条件"
    );

    let types = q("type:image;video");
    assert!(types.accepts("photo.PNG", false, 1, 0));
    assert!(types.accepts("clip.mkv", false, 1, 0));
    assert!(!types.accepts("notes.txt", false, 1, 0));
    assert!(!types.accepts("album", true, 0, 0));

    let over = q("size:>10mb");
    assert!(over.accepts("big.bin", false, 11 * 1024 * 1024, 0));
    assert!(!over.accepts("small.bin", false, 1024, 0));
    assert!(!over.accepts("bigdir", true, 0, 0), "size 过滤只针对文件");

    let range = q("size:1mb..10mb");
    assert!(range.accepts("one.bin", false, 1024 * 1024, 0), "下界包含");
    assert!(
        range.accepts("ten.bin", false, 10 * 1024 * 1024, 0),
        "上界包含"
    );
    assert!(!range.accepts("eleven.bin", false, 10 * 1024 * 1024 + 1, 0));

    let recent = q("dm:7d");
    assert!(recent.accepts("fresh.txt", false, 1, clock().now - 3_600));
    assert!(!recent.accepts("stale.txt", false, 1, clock().now - 30 * 86_400));

    let today = q("dm:today");
    assert!(today.accepts("today.txt", false, 1, clock().now - 60));
    assert!(!today.accepts("lastweek.txt", false, 1, clock().now - 8 * 86_400));

    assert!(q("file:").accepts("a.txt", false, 1, 0));
    assert!(!q("file:").accepts("folder", true, 0, 0));
    assert!(q("folder:").accepts("folder", true, 0, 0));
    assert!(!q("folder:").accepts("a.txt", false, 1, 0));

    let wildcard = q("*.png");
    assert!(
        wildcard.accepts("PHOTO.PNG", false, 1, 0),
        "*.png 忽略大小写"
    );
    assert!(!wildcard.accepts("photo.jpg", false, 1, 0));

    let glob = q("report*");
    assert!(glob.accepts("report-2026.pdf", false, 1, 0));
    assert!(
        !glob.accepts("my-report.pdf", false, 1, 0),
        "通配符覆盖整个名称"
    );
}

// ── C2 `!` 排除 ───────────────────────────────────────────────────────────

#[test]
fn eval_ac05_c2_exclusions_by_word_extension_path_and_glob() {
    let ex = q("!debug !*.log !ext:tmp;bak !*_old* !path:target");
    assert!(ex.has_filters());
    assert!(!ex.is_empty());
    assert!(
        !ex.accepts("debug_main.rs", false, 10, 1),
        "!debug 排除名称含该子串"
    );
    assert!(
        !ex.accepts("DEBUG_APP.TXT", false, 10, 1),
        "排除词大小写无关"
    );
    assert!(!ex.accepts("trace.log", false, 10, 1), "!*.log 排除扩展名");
    assert!(
        !ex.accepts("cache.TMP", false, 10, 1),
        "!ext:tmp;bak 大小写无关"
    );
    assert!(!ex.accepts("restore.BAK", false, 10, 1));
    assert!(
        !ex.accepts("report_old_v2.docx", false, 10, 1),
        "!*_old* 通配排除"
    );
    assert!(ex.accepts("main.rs", false, 10, 1), "不应误伤无关名称");

    assert!(ex.needs_path_check());
    assert!(!ex.accepts_path(r"D:\repo\target\app.rs"));
    assert!(
        !ex.accepts_path("D:/REPO/Target/app.rs"),
        "!path 大小写无关且 / 等价"
    );
    assert!(ex.accepts_path(r"D:\repo\src\app.rs"));
    // path 词是完整路径的子串匹配：`target` 也会匹配 `targeted`，所以排除时要用足够具体的片段。
    assert!(ex.accepts_path(r"D:\repo\other\app.rs"));
}

#[test]
fn eval_ac05_c2_extension_exclusions_do_not_hit_folders() {
    let ex = q("!*.log !ext:tmp;bak");
    assert!(
        ex.accepts("logs.log", true, 0, 0),
        "AC-05.C2：扩展名排除不应误排除目录"
    );
    assert!(ex.accepts("cache.tmp", true, 0, 0));
    assert!(!ex.accepts("app.log", false, 10, 1));
    assert!(!ex.accepts("cache.tmp", false, 10, 1));
}

// ── C3 `|` 或逻辑 ─────────────────────────────────────────────────────────

#[test]
fn eval_ac05_c3_or_logic_spaced_compact_and_extension_equivalence() {
    let spaced = q("*.png | *.jpg");
    let compact = q("*.png|*.jpg");
    let ext = q("ext:png | ext:jpg");
    let list = q("ext:png;jpg");
    assert_eq!(spaced, compact, "空格写法与紧凑写法等价");
    assert_eq!(spaced, ext, "*.x | *.y 等价于 ext:x | ext:y");
    assert_eq!(spaced, list, "ext:x | ext:y 等价于 ext:x;y");
    for name in ["a.PNG", "b.Jpg", "c.png"] {
        assert!(spaced.accepts(name, false, 1, 1), "{name}");
    }
    assert!(!spaced.accepts("d.gif", false, 1, 1));

    let words = q("foo | bar");
    assert!(words.accepts("my_foo.txt", false, 1, 1));
    assert!(words.accepts("BAR.txt", false, 1, 1), "子串大小写无关");
    assert!(!words.accepts("baz.txt", false, 1, 1));

    // 组内 OR、组间/排除为 AND。
    let mixed = q("report | summary !draft");
    assert!(mixed.accepts("q4_report.pdf", false, 1, 1));
    assert!(mixed.accepts("exec_summary.pdf", false, 1, 1));
    assert!(
        !mixed.accepts("report_draft.pdf", false, 1, 1),
        "排除优先于 OR 命中"
    );
    assert!(!mixed.accepts("other.pdf", false, 1, 1));

    let two_groups = q("alpha | beta gamma | delta");
    assert!(two_groups.accepts("alpha_gamma.txt", false, 1, 1));
    assert!(two_groups.accepts("beta_delta.txt", false, 1, 1));
    assert!(
        !two_groups.accepts("alpha_omega.txt", false, 1, 1),
        "另一组也必须命中"
    );

    let quoted = q("\"a|b\"");
    assert!(quoted.or_groups.is_empty(), "引号内的 | 不是 OR 运算符");
}

// ── C4 `path:` 完整路径 ───────────────────────────────────────────────────

#[test]
fn eval_ac05_c4_path_terms_match_full_path_not_just_name() {
    let ex = q(r"path:src\index *.rs !path:target");
    assert!(ex.needs_path_check());
    assert!(
        ex.accepts_path(r"D:\repo\SRC\index\search.rs"),
        "大小写无关"
    );
    assert!(
        ex.accepts_path("D:/repo/src/index/search.rs"),
        "/ 与 \\ 等价"
    );
    assert!(
        !ex.accepts_path(r"D:\repo\target\src\index\gen.rs"),
        "!path 排除"
    );
    assert!(
        !ex.accepts_path(r"D:\repo\src\app\main.rs"),
        "path 条件必须命中"
    );
    assert!(ex.accepts("search.rs", false, 10, 1), "名称条件本身仍成立");

    let plain = q("*.rs");
    assert!(!plain.needs_path_check(), "无 path 条件不启用路径检查");
    assert!(plain.accepts_path(r"anywhere\without\match"));

    let quoted = q(r#"path:"my docs" pdf"#);
    assert!(quoted.accepts_path(r"C:\Users\me\My Docs\pdf\a.pdf"));
    assert!(!quoted.accepts_path(r"C:\Users\me\MyDocs\a.pdf"));

    let both = q(r"path:proj path:src app");
    assert!(
        both.accepts_path(r"C:\proj\src\app.rs"),
        "多个 path 条件同时满足"
    );
    assert!(both.accepts_path("C:/proj/src/app.rs"));
    assert!(!both.accepts_path(r"C:\proj\app.rs"));
    assert!(!both.accepts_path(r"C:\other\src\app.rs"));
}

// ── C5 `regex:` 与正则错误 ────────────────────────────────────────────────

#[test]
fn eval_ac05_c5_regex_matches_names_case_insensitively_and_fails_safe() {
    let ex = q(r"regex:^app_\d+\.rs$");
    assert!(!ex.regex_invalid);
    assert!(ex.accepts("APP_42.rs", false, 1, 1), "默认不区分大小写");
    assert!(!ex.accepts("app_abc.rs", false, 1, 1));
    assert!(!ex.accepts("xapp_1.rs", false, 1, 1), "锚点覆盖整个名称");

    let spaced = q(r#"regex:"^my file\d+\.txt$""#);
    assert!(!spaced.regex_invalid, "带空格的引号正则应可解析");
    assert!(spaced.accepts("My File7.txt", false, 1, 1));
    assert!(!spaced.accepts("other.txt", false, 1, 1));

    let bad = q("regex:[unclosed");
    assert!(bad.regex_invalid, "非法/未完成正则应被标记");
    assert!(!bad.is_empty(), "非法正则是有效输入，不应静默当作空查询");
    assert!(
        !bad.accepts("anything.txt", false, 1, 1),
        "非法正则不应放出命中"
    );

    let placeholder = q("regex:");
    assert!(!placeholder.regex_invalid, "正在输入的 regex: 占位不误报");
    assert!(placeholder.regex.is_none());
    assert!(placeholder.is_empty());
}

// ── C6 界面四条示例按声明语义可执行 ──────────────────────────────────────

#[test]
fn eval_ac05_c6_overlay_examples_are_valid_queries() {
    let ex1 = q("ext:pdf;docx dm:7d");
    assert_eq!(ex1.ext, ["pdf", "docx"]);
    assert!(ex1.modified.is_some());
    assert!(ex1.accepts("report.pdf", false, 100, clock().now - 86_400));
    assert!(ex1.accepts("report.DOCX", false, 100, clock().now - 86_400));
    assert!(!ex1.accepts("report.txt", false, 100, clock().now - 86_400));
    assert!(!ex1.accepts("old.pdf", false, 100, clock().now - 30 * 86_400));

    let ex2 = q("*.png | *.jpg");
    assert!(ex2.accepts("cover.png", false, 1, 0));
    assert!(ex2.accepts("thumb.JPG", false, 1, 0));
    assert!(!ex2.accepts("anim.gif", false, 1, 0));

    let ex3 = q("path:downloads !tmp");
    assert_eq!(ex3.path_terms, ["downloads"]);
    assert_eq!(ex3.exclude_terms, ["tmp"]);
    assert!(ex3.accepts_path(r"C:\Users\me\Downloads\report.pdf"));
    assert!(ex3.accepts("report.pdf", false, 10, 1));
    assert!(
        !ex3.accepts("tmp_notes.txt", false, 10, 1),
        "!tmp 排除名称含 tmp 的项"
    );

    let ex4 = q(r"regex:^2026.*");
    assert!(!ex4.regex_invalid);
    assert!(ex4.accepts("2026-report.pdf", false, 1, 0));
    assert!(!ex4.accepts("report-2026.pdf", false, 1, 0));
}

/// 探索性探测（不是缺陷断言）：示例 `path:downloads !tmp` 的 `!tmp` 在实现里只排除
/// “名称”含 tmp 的项，不排除位于 tmp 文件夹中的文件；要排除该文件夹需写 `!path:tmp`。
/// 该测试记录这一声明语义，供产品判断示例说明“并排除 tmp”是否会被用户误读。
#[test]
fn probe_ac05_c6_example_bang_tmp_is_name_based_not_folder_based() {
    let ex3 = q("path:downloads !tmp");
    assert!(
        ex3.accepts("report.pdf", false, 10, 1),
        "名称为 report.pdf 的文件不受 !tmp 影响"
    );
    assert!(ex3.accepts_path(r"C:\Users\me\Downloads\tmp\report.pdf"));
    assert!(
        !ex3.accepts("tmp_notes.txt", false, 10, 1),
        "名称含 tmp 的项被排除"
    );
    let by_path = q("path:downloads !path:tmp");
    assert!(by_path.accepts_path(r"C:\Users\me\Downloads\report.pdf"));
    assert!(!by_path.accepts_path(r"C:\Users\me\Downloads\tmp\report.pdf"));
}

// ── C7 健壮性 ─────────────────────────────────────────────────────────────

#[test]
fn eval_ac05_c7_odd_inputs_parse_and_filter_without_panicking() {
    let inputs = [
        "",
        "   ",
        "!",
        "|",
        "||",
        "!!!",
        "path:",
        "!path:",
        "regex:",
        "ext:",
        "size:abc",
        "size:>999999999999999999999tb",
        "dm:banana",
        "type:banana",
        "!!debug",
        "a|b|c",
        "\"\"",
        "a\"b",
        "ext:.png",
        "name:value",
        "date:2026-01-01",
        "foo:bar",
        "？全角？",
        "项目 报告",
    ];
    for input in inputs {
        let parsed = q(input);
        let _ = parsed.accepts("a.txt", false, 1, 1);
        let _ = parsed.accepts("报告.docx", false, 1, 1);
        let _ = parsed.accepts("folder", true, 0, 0);
        let _ = parsed.accepts_path(r"C:\proj\a.txt");
        let _ = parsed.is_empty();
        let _ = parsed.has_filters();
    }

    // 未知 `xxx:` 维持上游行为：当普通名称文本，不算过滤器。
    let unknown = q("foo:bar");
    assert_eq!(unknown.text, "foo:bar");
    assert!(!unknown.has_filters());

    // 极长词不崩溃，路径词可匹配。
    let long = "a".repeat(10_000);
    let long_query = q(&format!("path:{long}"));
    assert!(long_query.accepts_path(&format!(r"C:\{long}\a.txt")));

    // 中文路径词。
    let chinese = q(r"path:项目 src");
    assert!(chinese.accepts_path(r"D:\工作\项目\src\app.rs"));
    assert!(!chinese.accepts_path(r"D:\工作\归档\app.rs"));

    // 嵌套引号 / 正则内引号不 panic。
    let _ = q(r#"a "b c" d"#);
    let _ = q(r#"regex:"[a-z]+(\"x\")?""#);
}
