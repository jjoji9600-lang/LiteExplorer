// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.
// t6 独立复测新增（测试先行；不改业务代码）：AUD-09 / T-PATH-01 的另外两个独立场景，
// 用于验证该缺陷不是原 3 个用例的夹具偶然，并补齐审计中提到的 `!path:` + limit=100 与
// “移入路径范围”的边界（AC-05.C4 / AC-07.C2）。

//! t6 独立确认：move 后 path:/!path: 候选窗口截断的额外场景。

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

/// 与 IndexService::search_until 相同的主索引 + delta 合并方式（不含窄化缓存）。
fn found(index: &Arc<Index>, delta: Option<&Delta>, text: &str, limit: usize) -> Vec<String> {
    let query = q(text);
    let search = Search {
        query: &query,
        limit,
        show_hidden: false,
        threads: 2,
        within: None,
        collect_matched: false,
        cancel: None,
    };
    let main = index.search_with(&search, delta).hits;
    let mut hits: Vec<IndexHit> = match delta {
        Some(delta) => merge_hits(main, delta.search(&search).hits, limit),
        None => main,
    };
    hits.sort_by(|a, b| a.path.cmp(&b.path));
    hits.into_iter()
        .map(|h| h.path.display().to_string())
        .collect()
}

fn moved_dir() -> Seen {
    Seen {
        is_dir: true,
        hidden: false,
        cloud: false,
        attrs: 0,
        size: 0,
        modified: 0,
    }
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

/// 独立场景 1：文件夹被“移入”path 范围后，查询应能找到其下文件（移入而非移出）。
/// 数据项 C:\data\app_*.txt（150 个，排名更高）占满窗口；把 C:\old 移到 C:\keep\old 后，
/// `path:keep app` 应返回 C:\keep\old 下两个文件。无 delta 时该查询应为空（路径不匹配）。
#[test]
fn eval_ac07_c2_folder_moved_into_path_scope_is_found() {
    let fs = FakeFs::new();
    let data: Vec<Entry> = (0..150).map(|i| file(&format!("app_{i:04}.txt"))).collect();
    fs.insert_dir(r"C:\data", data);
    fs.insert_dir(
        r"C:\old",
        vec![
            file("zzzzzzzzzzzzzzzzzzzz_app_1.txt"),
            file("zzzzzzzzzzzzzzzzzzzz_app_2.txt"),
        ],
    );
    fs.insert_dir(r"C:\keep", vec![]);
    let index = build_index(&fs);

    // 前提：按名称排名前 5 的命中全来自 C:\data。
    let top = found(&index, None, "app", 5);
    assert_eq!(top.len(), 5);
    assert!(
        top.iter().all(|p| p.starts_with(r"C:\data\")),
        "夹具前提失败：前 5 名不是 data 项：{top:?}"
    );
    // 对照：移动前 path:keep 不匹配 old 下文件。
    assert!(found(&index, None, "path:keep app", 5).is_empty());

    let mut delta = Delta::new(Arc::clone(&index));
    let rec = delta.record_move(
        Path::new(r"C:\old"),
        Path::new(r"C:\keep\old"),
        &moved_dir(),
    );
    assert!(
        matches!(rec, Recorded::Moved { .. }),
        "前提：old -> keep\\old 应记录为 move，实际 {rec:?}"
    );
    assert!(delta.has_moves());

    let expected = vec![
        r"C:\keep\old\zzzzzzzzzzzzzzzzzzzz_app_1.txt".to_owned(),
        r"C:\keep\old\zzzzzzzzzzzzzzzzzzzz_app_2.txt".to_owned(),
    ];
    let after = found(&index, Some(&delta), "path:keep app", 5);
    assert_eq!(
        after, expected,
        "AC-07.C2：文件夹移入 path:keep 范围并发生 move 后，新路径下的命中被漏掉：{after:?}"
    );
}

/// 独立场景 2：浮层上限 limit=100 时 `!path:data app` 也被同一候选窗口截断。
/// 2100 个 C:\data\app_*.txt + C:\keep 下 2 个长名 app 文件 + 无关文件夹 move。
#[test]
fn eval_ac07_c2_not_path_filter_at_overlay_limit_100_with_unrelated_move() {
    let fs = FakeFs::new();
    let data: Vec<Entry> = (0..2100)
        .map(|i| file(&format!("app_{i:04}.txt")))
        .collect();
    fs.insert_dir(r"C:\data", data);
    fs.insert_dir(
        r"C:\keep",
        vec![
            file("zzzzzzzzzzzzzzzz_keep_app_1.txt"),
            file("zzzzzzzzzzzzzzzz_keep_app_2.txt"),
        ],
    );
    fs.insert_dir(r"C:\misc", vec![dir("old"), dir("other")]);
    fs.insert_dir(r"C:\misc\old", vec![file("note.txt")]);
    let index = build_index(&fs);
    let expected = vec![
        r"C:\keep\zzzzzzzzzzzzzzzz_keep_app_1.txt".to_owned(),
        r"C:\keep\zzzzzzzzzzzzzzzz_keep_app_2.txt".to_owned(),
    ];
    let limit = 100;

    let top = found(&index, None, "app", limit);
    assert_eq!(top.len(), limit);
    assert!(
        top.iter().all(|p| p.starts_with(r"C:\data\")),
        "夹具前提失败：前 {limit} 名不是 data 项"
    );
    assert_eq!(found(&index, None, "!path:data app", limit), expected);

    let mut delta = Delta::new(Arc::clone(&index));
    let rec = delta.record_move(
        Path::new(r"C:\misc\old"),
        Path::new(r"C:\misc\renamed"),
        &moved_dir(),
    );
    assert!(
        matches!(rec, Recorded::Moved { .. }),
        "record_move: {rec:?}"
    );
    assert!(delta.has_moves());

    let after = found(&index, Some(&delta), "!path:data app", limit);
    assert_eq!(
        after, expected,
        "AC-07.C2：limit=100 时无关 move 后 !path:data 的命中被候选窗口漏掉：{after:?}"
    );
}
