// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.
// 评估用新增测试（t3 测试先行）：索引级验收 —— Everything 风格过滤在索引命中、
// 目录遍历与变更增量（delta / 移动后复核）上的语义（AC-05、AC-07.C2）。
//
// 需要 `--features test-support` 才能使用内存文件系统 FakeFs；不修改业务源码或既有测试。
// 期望值来自 01-product-brief.md §4.2 AC-05 / AC-07.C1-C2 的声明，而不是对当前行为的记录。

//! 评估验收测试：索引级 Everything 风格过滤与变更后路径复核（新增，不改业务代码）。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use arke_core::entry::{Entry, EntryKind};
use arke_core::fake::FakeFs;
use arke_core::index::{BuildProgress, Delta, Index, IndexHit, Recorded, Search, Seen, merge_hits};
use arke_core::index_query::{Clock, Query};

fn file(name: &str) -> Entry {
    Entry::new(name, EntryKind::File, 1, None, 0)
}

fn dir(name: &str) -> Entry {
    Entry::new(name, EntryKind::Dir, 0, None, 0)
}

fn q(text: &str) -> Query {
    Query::parse(text, Clock::default())
}

fn build(fs: &Arc<FakeFs>, root: &str) -> Index {
    Index::build(
        fs.as_ref(),
        &[PathBuf::from(root)],
        2,
        &AtomicBool::new(false),
        &BuildProgress::default(),
        &|| {},
        false,
    )
}

fn sorted_paths(hits: &[IndexHit]) -> Vec<String> {
    let mut out: Vec<String> = hits.iter().map(|h| h.path.display().to_string()).collect();
    out.sort();
    out
}

fn names(index: &Index, text: &str) -> Vec<String> {
    sorted_paths(&index.find(&q(text), 100, false, 2))
}

/// 与 `IndexService::search_until` 相同的主索引 + delta 合并方式：
/// 主索引命中路径以 delta 为准，delta 自己的命中一并合并。
fn found_with_delta(index: &Arc<Index>, delta: &Delta, text: &str) -> Vec<String> {
    let query = q(text);
    let search = Search {
        query: &query,
        limit: 100,
        show_hidden: false,
        threads: 2,
        within: None,
        collect_matched: false,
        cancel: None,
    };
    let main = index.search_with(&search, Some(delta)).hits;
    let mine = delta.search(&search).hits;
    sorted_paths(&merge_hits(main, mine, 100))
}

/// 验收夹具：覆盖多级目录、扩展名大小写、路径中含 src / target / tmp 等片段。
fn fixture() -> Arc<FakeFs> {
    let fs = FakeFs::new();
    fs.insert_dir(
        r"C:\",
        vec![
            dir("proj"),
            dir("target"),
            dir("archive"),
            dir("downloads"),
            dir("my docs"),
        ],
    );
    fs.insert_dir(
        r"C:\proj",
        vec![
            dir("src"),
            dir("src2"),
            dir("sub"),
            dir("folder.log"),
            file("notes.log"),
            file("report_old.docx"),
            file("report.docx"),
            file("budget.docx"),
            file("plan.pdf"),
            file("cover.PNG"),
            file("thumb.jpg"),
        ],
    );
    fs.insert_dir(
        r"C:\proj\src",
        vec![
            dir("nested"),
            file("app_1.rs"),
            file("app_2.rs"),
            file("app_debug.rs"),
            file("helper.rs"),
            file("cover.png"),
            file("thumb.jpg"),
            file("notes.log"),
            file("data.bak"),
            file("archive.tmp"),
        ],
    );
    fs.insert_dir(
        r"C:\proj\src\nested",
        vec![file("app_3.rs"), file("keep.txt")],
    );
    fs.insert_dir(r"C:\proj\src2", vec![file("app_4.rs"), file("helper.rs")]);
    fs.insert_dir(r"C:\proj\sub", vec![file("folder.log")]);
    fs.insert_dir(r"C:\proj\folder.log", vec![file("inner.txt")]);
    fs.insert_dir(r"C:\target", vec![file("app_9.rs")]);
    fs.insert_dir(r"C:\archive", vec![file("app_7.rs"), file("old_backup.rs")]);
    fs.insert_dir(
        r"C:\downloads",
        vec![
            dir("tmp"),
            file("report.pdf"),
            file("tmp_notes.txt"),
            file("notes.txt"),
        ],
    );
    fs.insert_dir(r"C:\downloads\tmp", vec![file("report.pdf")]);
    fs.insert_dir(r"C:\my docs", vec![file("plan.pdf"), file("deep.pdf")]);
    fs.insert_dir(r"C:\my docs\deep", vec![file("plan.pdf")]);
    fs
}

// ── AC-05：索引命中上的排除 / OR / path / regex ───────────────────────────

#[test]
fn eval_ac05_index_exclusions_filter_hits_across_folders() {
    let fs = fixture();
    let index = build(&fs, r"C:\");

    // `!` 排除词 / 通配 / 路径；!path:target 应排除 C:\target 下的 app_9。
    assert_eq!(
        names(&index, r"*.rs !debug !path:target"),
        [
            r"C:\archive\app_7.rs",
            r"C:\archive\old_backup.rs",
            r"C:\proj\src2\app_4.rs",
            r"C:\proj\src2\helper.rs",
            r"C:\proj\src\app_1.rs",
            r"C:\proj\src\app_2.rs",
            r"C:\proj\src\helper.rs",
            r"C:\proj\src\nested\app_3.rs",
        ]
    );

    // 大小写变体与紧凑写法应一致。
    assert_eq!(
        names(&index, r"*.rs !DEBUG !path:TARGET"),
        names(&index, r"*.rs !debug !path:target")
    );

    // 扩展名排除：notes.log 被排除；大小写无关的 .BAK/.TMP 也被排除。
    let excluded = names(&index, r"* !*.log !ext:tmp;bak !*_old*");
    for gone in [
        r"C:\proj\notes.log",
        r"C:\proj\src\notes.log",
        r"C:\proj\sub\folder.log",
        r"C:\proj\src\archive.tmp",
        r"C:\proj\src\data.bak",
        r"C:\proj\report_old.docx",
    ] {
        assert!(!excluded.iter().any(|p| p == gone), "{gone} 应被排除");
    }
    for kept in [
        r"C:\proj\report.docx",
        r"C:\proj\src\app_1.rs",
        r"C:\proj\src\nested\app_3.rs",
        r"C:\proj\src2\app_4.rs",
    ] {
        assert!(excluded.iter().any(|p| p == kept), "{kept} 不应被排除");
    }
    assert!(!names(&index, r"notes !*.log").iter().any(|p| {
        Path::new(p)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("log"))
    }));
}

#[test]
fn eval_ac05_index_extension_exclusion_keeps_directories() {
    let fs = fixture();
    let index = build(&fs, r"C:\");

    // 目录 folder.log 的名称被通配符命中，但扩展名排除不应把目录排除。
    let hits = names(&index, r"*folder.log* !*.log");
    assert!(
        hits.iter().any(|p| p == r"C:\proj\folder.log"),
        "!*.log 不应误排除同名目录；实际：{hits:?}"
    );
    assert!(
        !hits.iter().any(|p| p.ends_with(r"C:\proj\sub\folder.log")),
        "同名的文件仍应被排除；实际：{hits:?}"
    );
}

#[test]
fn eval_ac05_index_or_groups_are_equivalent_and_case_insensitive() {
    let fs = fixture();
    let index = build(&fs, r"C:\");

    let expected = [
        r"C:\proj\cover.PNG",
        r"C:\proj\src\cover.png",
        r"C:\proj\src\thumb.jpg",
        r"C:\proj\thumb.jpg",
    ];
    assert_eq!(names(&index, r"*.png | *.jpg"), expected);
    assert_eq!(names(&index, r"*.png|*.jpg"), expected);
    assert_eq!(names(&index, r"ext:png | ext:jpg"), expected);
    assert_eq!(names(&index, r"ext:png;jpg"), expected);
    assert_eq!(names(&index, r"ext:PNG | ext:JPG"), expected);

    assert_eq!(
        names(&index, r"helper | budget !*.txt"),
        [
            r"C:\proj\budget.docx",
            r"C:\proj\src2\helper.rs",
            r"C:\proj\src\helper.rs",
        ]
    );
    assert_eq!(
        names(&index, r"helper | notes !*.log"),
        [
            r"C:\downloads\notes.txt",
            r"C:\downloads\tmp_notes.txt",
            r"C:\proj\src2\helper.rs",
            r"C:\proj\src\helper.rs",
        ]
    );
}

#[test]
fn eval_ac05_index_path_terms_use_full_path() {
    let fs = fixture();
    let index = build(&fs, r"C:\");

    // 仅 path: 条件（没有名称词）时也按完整路径筛选（尾随分隔符限定文件夹 archive）。
    assert_eq!(
        names(&index, r"path:archive\"),
        [r"C:\archive\app_7.rs", r"C:\archive\old_backup.rs",]
    );

    // / 与 \ 等价、大小写无关；名称词限定为 app。
    assert_eq!(
        names(&index, r"path:PROJ/SRC app"),
        [
            r"C:\proj\src2\app_4.rs",
            r"C:\proj\src\app_1.rs",
            r"C:\proj\src\app_2.rs",
            r"C:\proj\src\app_debug.rs",
            r"C:\proj\src\nested\app_3.rs",
        ]
    );
    assert_eq!(
        names(&index, r"path:proj\src app"),
        names(&index, r"path:PROJ/SRC app")
    );

    // `!path:` 排除整个 C:\target 子树（含其目录本身）。
    assert_eq!(
        names(&index, r"path:app !path:target"),
        [
            r"C:\archive\app_7.rs",
            r"C:\proj\src2\app_4.rs",
            r"C:\proj\src\app_1.rs",
            r"C:\proj\src\app_2.rs",
            r"C:\proj\src\app_debug.rs",
            r"C:\proj\src\nested\app_3.rs",
        ]
    );

    // path: 带引号可包含空格。
    assert_eq!(
        names(&index, r#"path:"my docs" plan"#),
        [r"C:\my docs\deep\plan.pdf", r"C:\my docs\plan.pdf",]
    );
    assert_eq!(
        names(&index, r#"path:"my docs/deep" plan"#),
        [r"C:\my docs\deep\plan.pdf",]
    );

    // 示例 3：`path:downloads !tmp`。
    // `!tmp` 按声明是名称子串排除；tmp 目录本身不因目录名而被排除。
    assert_eq!(
        names(&index, "path:downloads !tmp"),
        [
            r"C:\downloads",
            r"C:\downloads\notes.txt",
            r"C:\downloads\report.pdf",
            r"C:\downloads\tmp\report.pdf",
        ]
    );
    // 如意图是排除 tmp 目录，需要 `!path:tmp`（由路径过滤负责）。
    assert_eq!(
        names(&index, "path:downloads !path:tmp"),
        [
            r"C:\downloads",
            r"C:\downloads\notes.txt",
            r"C:\downloads\report.pdf",
        ]
    );
}

#[test]
fn eval_ac05_index_regex_filters_and_invalid_regex_yields_no_hits() {
    let fs = fixture();
    let index = build(&fs, r"C:\");

    assert_eq!(
        names(&index, r"regex:^app_\d+\.rs$ !path:target"),
        [
            r"C:\archive\app_7.rs",
            r"C:\proj\src2\app_4.rs",
            r"C:\proj\src\app_1.rs",
            r"C:\proj\src\app_2.rs",
            r"C:\proj\src\nested\app_3.rs",
        ]
    );
    assert_eq!(
        names(&index, r"regex:^app_[12]\.rs$ path:proj"),
        [r"C:\proj\src\app_1.rs", r"C:\proj\src\app_2.rs"]
    );
    assert_eq!(
        names(&index, r"regex:^HELPER\.rs$"),
        [r"C:\proj\src2\helper.rs", r"C:\proj\src\helper.rs",]
    );
    // 非法正则在索引层安全返回空，而不是当普通文本放出大批结果或 panic。
    assert!(names(&index, "regex:[unclosed").is_empty());
    assert!(names(&index, "regex:(unclosed").is_empty());
}

// ── AC-07.C2：移动 / 删除 / 新建后，path: 与 !path: 仍正确 ────────────────

fn moved_fixture() -> (Arc<FakeFs>, Arc<Index>) {
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\", vec![dir("proj"), dir("archive")]);
    fs.insert_dir(r"C:\proj", vec![dir("src"), dir("other")]);
    fs.insert_dir(
        r"C:\proj\src",
        vec![
            dir("deep"),
            file("app_1.rs"),
            file("app_2.rs"),
            file("notes.log"),
        ],
    );
    fs.insert_dir(r"C:\proj\src\deep", vec![file("app_3.rs")]);
    fs.insert_dir(r"C:\proj\other", vec![file("app_9.rs")]);
    fs.insert_dir(r"C:\archive", vec![file("existing.txt")]);
    let mut index = build(&fs, r"C:\");
    index.index_children();
    (fs, Arc::new(index))
}

#[test]
fn eval_ac07_c2_folder_move_updates_path_and_exclusion_filters() {
    let (_fs, index) = moved_fixture();
    let mut delta = Delta::new(Arc::clone(&index));
    let moved_dir = Seen {
        is_dir: true,
        hidden: false,
        cloud: false,
        attrs: 0,
        size: 0,
        modified: 0,
    };
    let rec = delta.record_move(
        Path::new(r"C:\proj\src"),
        Path::new(r"C:\archive\src"),
        &moved_dir,
    );
    assert!(
        matches!(rec, Recorded::Moved { .. }),
        "move 应作为整体移动记录：{rec:?}"
    );
    assert!(delta.has_moves());

    // 移入 path 范围的项应出现在新路径下（含嵌套子目录）。
    assert_eq!(
        found_with_delta(&index, &delta, r"path:archive\src app_1|app_2|app_3"),
        [
            r"C:\archive\src\app_1.rs",
            r"C:\archive\src\app_2.rs",
            r"C:\archive\src\deep\app_3.rs",
        ]
    );
    // 移出 path 范围的项不得继续以旧路径命中（尾随分隔符避免子串误配 proj\src2）。
    assert!(
        found_with_delta(&index, &delta, r"path:proj\src\ app_1|app_2|app_3").is_empty(),
        "移动后旧路径仍命中：{:?}",
        found_with_delta(&index, &delta, r"path:proj\src\ app_1|app_2|app_3")
    );
    // !path: 也按新路径生效：被移入 archive 的项不能再留在“非 archive”集合里。
    assert!(
        found_with_delta(&index, &delta, r"!path:archive app_1|app_2|app_3").is_empty(),
        "移动后 !path 仍按旧路径排除：{:?}",
        found_with_delta(&index, &delta, r"!path:archive app_1|app_2|app_3")
    );
    assert_eq!(
        found_with_delta(&index, &delta, r"!path:archive app_9"),
        [r"C:\proj\other\app_9.rs"]
    );
    // 嵌套 !path 条件同样按新路径判断。
    assert_eq!(
        found_with_delta(&index, &delta, r"path:archive !path:deep app_1|app_2|app_3"),
        [r"C:\archive\src\app_1.rs", r"C:\archive\src\app_2.rs"]
    );
    // 不带 path 的普通名称查询也返回新路径。
    assert_eq!(
        found_with_delta(&index, &delta, "app_1"),
        [r"C:\archive\src\app_1.rs"]
    );
}

#[test]
fn eval_ac07_c2_created_renamed_removed_items_respect_path_filters() {
    let (_fs, index) = moved_fixture();
    let mut delta = Delta::new(Arc::clone(&index));
    let seen_file = Seen {
        is_dir: false,
        hidden: false,
        cloud: false,
        attrs: 0,
        size: 10,
        modified: 1_700_000_000,
    };

    // 新建：记录在 archive 下。
    let new_path = Path::new(r"C:\archive\new_app.rs");
    delta.record(new_path, Some(&seen_file));
    assert_eq!(
        found_with_delta(&index, &delta, r"path:archive new_app"),
        [r"C:\archive\new_app.rs"]
    );
    assert!(
        found_with_delta(&index, &delta, r"path:proj new_app").is_empty(),
        "新文件不应出现在未记录的路径范围"
    );

    // 改名（旧路径消失、新路径出现）。
    delta.record(Path::new(r"C:\proj\src\app_2.rs"), None);
    delta.record(Path::new(r"C:\proj\src\app_two.rs"), Some(&seen_file));
    assert_eq!(
        found_with_delta(&index, &delta, r"path:proj\src app_two"),
        [r"C:\proj\src\app_two.rs"]
    );
    assert!(
        found_with_delta(&index, &delta, r"path:proj\src app_2").is_empty(),
        "改名后旧名不应继续命中"
    );

    // 删除：不得再命中，也不能因为 path 过滤而残留旧结果。
    delta.record(Path::new(r"C:\proj\src\app_1.rs"), None);
    assert!(
        found_with_delta(&index, &delta, r"path:proj\src app_1").is_empty(),
        "删除后仍命中：{:?}",
        found_with_delta(&index, &delta, r"path:proj\src app_1")
    );
    assert_eq!(
        found_with_delta(&index, &delta, "app_1"),
        Vec::<String>::new()
    );
}
