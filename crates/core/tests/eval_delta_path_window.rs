// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.
// 评估用新增确认测试（t4 期间由程序员请求的 T-PATH-01，测试先行；不改业务代码）：
// 当 delta 中有任意文件夹移动且查询含 path: / !path: 时，Index::search_with 的扫描候选窗口
// （limit * 20）是否会让排在窗口之外、但满足路径条件的命中被漏掉（AC-05.C4 / AC-07.C2）。
//
// 需要 `--features test-support` 使用 FakeFs。期望值来自 AC 声明：path: / !path: 过滤
// 不应依赖是否有无关文件夹发生移动，也不应在候选窗口截断后漏掉满足路径条件的项。

//! 评估确认测试：delta 有移动时的路径过滤候选窗口（T-PATH-01）。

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

/// 与 `IndexService::search_until` 相同的主索引 + delta 合并方式（不含窄化缓存）。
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

const KEEP_A: &str = r"C:\keep\zzzzzzzzzzzzzzzz_keep_app_1.txt";
const KEEP_B: &str = r"C:\keep\zzzzzzzzzzzzzzzz_keep_app_2.txt";

/// `data_count` 个较短、以查询词开头的名称：在只按名称/得分取候选时排在前面，但路径不含 keep。
fn fixture(data_count: usize) -> Arc<Index> {
    let fs = FakeFs::new();
    let data: Vec<Entry> = (0..data_count)
        .map(|i| file(&format!("app_{i:04}.txt")))
        .collect();
    fs.insert_dir(r"C:\data", data);
    // 只有这两个满足 `path:keep`；名称更长、匹配位置靠后，排名靠后。
    fs.insert_dir(
        r"C:\keep",
        vec![
            file("zzzzzzzzzzzzzzzz_keep_app_1.txt"),
            file("zzzzzzzzzzzzzzzz_keep_app_2.txt"),
        ],
    );
    // 一个与查询无关的文件夹，稍后把 old 改名为 renamed，使 delta.has_moves() 为真。
    fs.insert_dir(r"C:\misc", vec![dir("old"), dir("other")]);
    fs.insert_dir(r"C:\misc\old", vec![file("note.txt")]);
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

fn expected() -> Vec<String> {
    vec![KEEP_A.to_owned(), KEEP_B.to_owned()]
}

/// 记录一次与查询无关的文件夹改名（移动），使 delta.has_moves() 为真。
fn unrelated_move(index: &Arc<Index>) -> Delta {
    let mut delta = Delta::new(Arc::clone(index));
    let moved_dir = Seen {
        is_dir: true,
        hidden: false,
        cloud: false,
        attrs: 0,
        size: 0,
        modified: 0,
    };
    let rec = delta.record_move(
        Path::new(r"C:\misc\old"),
        Path::new(r"C:\misc\renamed"),
        &moved_dir,
    );
    assert!(
        matches!(rec, Recorded::Moved { .. }),
        "前提：无关文件夹的改名应被记录为 move，实际 {rec:?}"
    );
    assert!(delta.has_moves());
    delta
}

/// 夹具前提 + 无 delta 的对照组：路径过滤正确工作，且按名称排名靠前的是 data 项。
fn check_premise_and_control(index: &Arc<Index>, limit: usize) {
    let top = found(index, None, "app", limit);
    assert_eq!(top.len(), limit, "前提：'app' 应有前 {limit} 个命中");
    assert!(
        top.iter().all(|p| p.starts_with(r"C:\data\")),
        "夹具前提失败：路径过滤前的前 {limit} 名不是 data 项：{top:?}"
    );
    assert_eq!(found(index, None, "path:keep app", limit), expected());
    assert_eq!(found(index, None, "!path:data app", limit), expected());
}

#[test]
fn eval_ac07_c2_move_delta_path_filter_keeps_matches_beyond_candidate_window() {
    let limit = 5;
    let index = fixture(150);
    check_premise_and_control(&index, limit);

    let delta = unrelated_move(&index);
    let after = found(&index, Some(&delta), "path:keep app", limit);
    assert_eq!(
        after,
        expected(),
        "AC-07.C2：delta 有无关文件夹移动后，path:keep 的命中被候选窗口截断漏掉"
    );
}

#[test]
fn eval_ac07_c2_move_delta_not_path_filter_keeps_matches_beyond_candidate_window() {
    let limit = 5;
    let index = fixture(150);
    check_premise_and_control(&index, limit);

    let delta = unrelated_move(&index);
    let after = found(&index, Some(&delta), "!path:data app", limit);
    assert_eq!(
        after,
        expected(),
        "AC-07.C2：delta 有无关文件夹移动后，!path:data 的命中被候选窗口截断漏掉"
    );
}

/// 用浮层真实的 `OVERLAY_LIMIT = 100`（`everything_search.rs:51`）复现同一路径：
/// 需要超过 100*20=2000 个排名更高但不满足 path 的项。
#[test]
fn eval_ac07_c2_move_delta_path_filter_at_overlay_limit_100() {
    let limit = 100;
    let index = fixture(2100);
    check_premise_and_control(&index, limit);

    let delta = unrelated_move(&index);
    assert_eq!(
        found(&index, None, "path:keep app", limit),
        expected(),
        "对照：无 delta 时 path:keep 应找到两个文件"
    );
    let after = found(&index, Some(&delta), "path:keep app", limit);
    assert_eq!(
        after,
        expected(),
        "AC-07.C2：limit=100（浮层上限）时，一次无关文件夹移动后 path:keep 的命中被漏掉"
    );
}
