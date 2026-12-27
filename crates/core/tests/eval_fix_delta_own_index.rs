// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.
// 修复轮 t2 新增守卫（先写后跑；不改业务源码或既有断言）：
// AUD-09 的修复必须同时覆盖两点——
// 1. delta 自己记录的条目搜索（Delta::search）也必须按“移动后的完整路径”过滤并返回真实新路径；
// 2. delta 自己条目较多时，path:/!path: 的满足者不能因 limit*20 候选窗口被截断而漏报。
// 期望语义来自公开文档：Delta::search 的路径“as they are now”，以及 AC-07.C2 的路径过滤完整性。

//! 修复轮守卫：delta 自身索引的 path_now 与 path 过滤条目搜索（AUD-09）。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use arke_core::entry::{Entry, EntryKind};
use arke_core::fake::FakeFs;
use arke_core::index::{BuildProgress, Delta, Index, Recorded, Search, Seen};
use arke_core::index_query::{Clock, Query};

fn file(name: &str) -> Entry {
    Entry::new(name, EntryKind::File, 1, None, 0)
}

fn dir(name: &str) -> Entry {
    Entry::new(name, EntryKind::Dir, 0, None, 0)
}

fn seen_file() -> Seen {
    Seen {
        is_dir: false,
        hidden: false,
        cloud: false,
        attrs: 0,
        size: 1,
        modified: 1_700_000_000,
    }
}

fn seen_dir() -> Seen {
    Seen {
        is_dir: true,
        hidden: false,
        cloud: false,
        attrs: 0,
        size: 0,
        modified: 1_700_000_000,
    }
}

fn search_for(text: &str) -> Query {
    Query::parse(text, Clock::default())
}

/// 只有 delta 自己的条目参与这次搜索：不调用主索引，也不 merge_hits。
/// 这样可直接检验 Delta 内部 items 的 path_now 与候选窗口。
fn search_delta(delta: &Delta, text: &str, limit: usize) -> Vec<String> {
    let query = search_for(text);
    let search = Search {
        query: &query,
        limit,
        show_hidden: false,
        threads: 2,
        within: None,
        collect_matched: false,
        cancel: None,
    };
    let mut hits = delta.search(&search).hits;
    hits.sort_by(|a, b| a.path.cmp(&b.path));
    hits.into_iter()
        .map(|h| h.path.display().to_string())
        .collect()
}

fn build_index(fs: &Arc<FakeFs>) -> Arc<Index> {
    let mut index = Index::build(
        fs.as_ref(),
        &[PathBuf::from(r"C:\")],
        2,
        &AtomicBool::new(false),
        &BuildProgress::default(),
        &|| {},
        false,
    );
    index.index_children();
    Arc::new(index)
}

/// 场景 A（path_now）：delta 自身记录的新条目位于刚移动的目录下。
/// 返回的完整路径必须是现在的 `C:\misc\renamed\...`，并且 path:renamed / !path:old 都能找到。
#[test]
fn eval_fix_delta_own_item_under_moved_folder_reports_current_path() {
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\misc", vec![dir("old"), dir("other")]);
    fs.insert_dir(r"C:\misc\old", vec![file("existing.txt")]);
    let index = build_index(&fs);
    let mut delta = Delta::new(Arc::clone(&index));

    let rec = delta.record_move(
        Path::new(r"C:\misc\old"),
        Path::new(r"C:\misc\renamed"),
        &seen_dir(),
    );
    assert!(
        matches!(rec, Recorded::Moved { .. }),
        "前提：old -> renamed 应记录为 move，实际 {rec:?}"
    );
    assert!(delta.has_moves());

    // 移动后，在同一个（已改名的）目录里新增一个文件，由 delta 自己记录。
    let parent = delta.find(Path::new(r"C:\misc\renamed"));
    assert!(parent.is_some(), "前提：移动后的 renamed 文件夹应可定位");
    let Some(parent) = parent else { return };
    let added = delta.put(parent, "fresh_note.txt", &seen_file(), None);
    assert!(added.is_some(), "前提：可在 renamed 下记录新文件");
    let Some(added) = added else { return };
    assert_eq!(
        delta.path_of(added),
        PathBuf::from(r"C:\misc\renamed\fresh_note.txt"),
        "Delta::path_of 应给出新路径"
    );

    assert_eq!(
        search_delta(&delta, "fresh_note", 5),
        vec![r"C:\misc\renamed\fresh_note.txt"],
        "Delta::search 返回的条目路径必须是移动后的真实路径"
    );
    assert_eq!(
        search_delta(&delta, "path:renamed fresh_note", 5),
        vec![r"C:\misc\renamed\fresh_note.txt"],
        "path_now：delta 自身条目的 path: 过滤应看到移动后的目录"
    );
    assert_eq!(
        search_delta(&delta, "!path:old fresh_note", 5),
        vec![r"C:\misc\renamed\fresh_note.txt"],
        "path_now：!path: 不应再按移动前目录排除 delta 自身条目"
    );
}

/// 场景 B（条目搜索完整性）：delta 自己记录了 150 个排在前面但不满足 path 的新文件，
/// 以及 2 个目标目录中的新文件。limit=5 时当前 limit*20=100 的候选窗口会把目标截掉；
/// Delta::search 自身必须穷尽满足路径的条目，而不是只扩大常数窗口。
#[test]
fn eval_fix_delta_own_entries_path_filter_is_exhaustive_beyond_candidate_window() {
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\bulk", vec![]);
    fs.insert_dir(r"C:\keep", vec![]);
    fs.insert_dir(r"C:\misc", vec![dir("old"), dir("other")]);
    fs.insert_dir(r"C:\misc\old", vec![]);
    let index = build_index(&fs);
    let mut delta = Delta::new(Arc::clone(&index));

    let bulk = delta.find(Path::new(r"C:\bulk"));
    assert!(bulk.is_some(), "前提：bulk 文件夹应可定位");
    let Some(bulk) = bulk else { return };
    for i in 0..150 {
        let added = delta.put(bulk, &format!("app_{i:04}.txt"), &seen_file(), None);
        assert!(added.is_some(), "前提：应能记录第 {i} 个 bulk 新文件");
    }
    let keep = delta.find(Path::new(r"C:\keep"));
    assert!(keep.is_some(), "前提：keep 文件夹应可定位");
    let Some(keep) = keep else { return };
    for i in 1..=2 {
        let added = delta.put(
            keep,
            &format!("zzzzzzzzzzzzzzzz_keep_app_{i}.txt"),
            &seen_file(),
            None,
        );
        assert!(added.is_some(), "前提：应能记录第 {i} 个 keep 新文件");
    }
    let rec = delta.record_move(
        Path::new(r"C:\misc\old"),
        Path::new(r"C:\misc\renamed"),
        &seen_dir(),
    );
    assert!(
        matches!(rec, Recorded::Moved { .. }),
        "record_move: {rec:?}"
    );
    assert!(delta.has_moves(), "前提：delta 应包含一次移动");

    // 夹具前提：按名称 'app' 排名靠前的都在 bulk（路径不满足 keep）。
    let top = search_delta(&delta, "app", 5);
    assert_eq!(top.len(), 5, "前提：'app' 应至少有 5 个 delta 条目命中");
    assert!(
        top.iter().all(|p| p.starts_with(r"C:\bulk\")),
        "夹具前提失败：前 5 名不是 bulk 项：{top:?}"
    );

    let expected = vec![
        r"C:\keep\zzzzzzzzzzzzzzzz_keep_app_1.txt".to_owned(),
        r"C:\keep\zzzzzzzzzzzzzzzz_keep_app_2.txt".to_owned(),
    ];
    let after_path = search_delta(&delta, "path:keep app", 5);
    assert_eq!(
        after_path, expected,
        "AUD-09：delta 自身索引在移动存在时，path:keep 的满足项被候选窗口截断漏掉"
    );
    let after_not_path = search_delta(&delta, "!path:bulk app", 5);
    assert_eq!(
        after_not_path, expected,
        "AUD-09：delta 自身索引在移动存在时，!path:bulk 的满足项被候选窗口截断漏掉"
    );
}
