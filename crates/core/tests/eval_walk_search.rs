// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.
// 评估用新增测试（t3 测试先行）：子目录/整机遍历搜索（SearchService::walk）上的
// Everything 风格过滤语义（AC-05.C2/C3/C4/C5、AC-05.C7）。
//
// 需要 `--features test-support` 才能使用内存文件系统 FakeFs；不修改业务源码或既有测试。
// 走的是与“在标签页查看全部”相同的内核遍历搜索路径（不经过新的浮层 UI）。

//! 评估验收测试：遍历搜索（SearchService）上的 Everything 风格过滤语义（新增，不改业务代码）。

use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use arke_core::entry::{Entry, EntryKind};
use arke_core::fake::FakeFs;
use arke_core::index_query::Clock;
use arke_core::search::{SearchResults, SearchService, SearchSink};
use arke_core::service::Gen;

fn file(name: &str) -> Entry {
    Entry::new(name, EntryKind::File, 1, None, 0)
}

fn dir(name: &str) -> Entry {
    Entry::new(name, EntryKind::Dir, 0, None, 0)
}

fn collect() -> (SearchSink, Receiver<SearchResults>) {
    let (tx, rx) = channel();
    let sink: SearchSink = Arc::new(move |results| {
        let _ = tx.send(results);
    });
    (sink, rx)
}

fn settle(rx: &Receiver<SearchResults>, generation: Gen) -> SearchResults {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let received = rx.recv_timeout(left);
        assert!(
            received.is_ok(),
            "遍历搜索在 15 秒内没有给出最终结果: {received:?}"
        );
        if let Ok(results) = received
            && results.generation == generation
            && !results.searching
        {
            return results;
        }
    }
}

fn rels(results: &SearchResults) -> Vec<String> {
    let mut out: Vec<String> = results.hits.iter().map(|h| h.rel.to_string()).collect();
    out.sort();
    out
}

fn start_fixture() -> (SearchService, Receiver<SearchResults>) {
    let fs = FakeFs::new();
    fs.insert_dir(
        r"C:\p",
        vec![
            dir("src"),
            dir("docs"),
            dir("target"),
            file("cover.png"),
            file("thumb.jpg"),
            file("notes.md"),
        ],
    );
    fs.insert_dir(
        r"C:\p\src",
        vec![
            dir("deep"),
            file("app_1.rs"),
            file("app_2.rs"),
            file("app_debug.rs"),
            file("helper.rs"),
            file("cover.PNG"),
            file("thumb.jpg"),
            file("notes.log"),
            file("archive.tmp"),
            file("data.bak"),
            file("report_old.docx"),
            file("report.docx"),
            file("report-2026.pdf"),
            file("draft_report.txt"),
        ],
    );
    fs.insert_dir(r"C:\p\src\deep", vec![file("app_3.rs"), file("keep.txt")]);
    fs.insert_dir(
        r"C:\p\docs",
        vec![
            file("guide.md"),
            file("report.pdf"),
            file("report_2026.docx"),
        ],
    );
    fs.insert_dir(r"C:\p\target", vec![file("app_9.rs"), file("note.txt")]);
    let (sink, rx) = collect();
    let service = SearchService::new(fs, sink);
    (service, rx)
}

#[test]
fn eval_ac05_walk_exclusions_or_groups_path_and_regex() {
    let (service, rx) = start_fixture();
    let root = std::path::PathBuf::from(r"C:\p");
    let clock = Clock::default();

    // 名称 + 排除词 + 路径排除。
    let g = service.start(root, false, r"*.rs !debug !path:target", clock);
    assert_eq!(
        rels(&settle(&rx, g)),
        [
            r"src\app_1.rs",
            r"src\app_2.rs",
            r"src\deep\app_3.rs",
            r"src\helper.rs",
        ],
        "!debug 与 !path:target 应在遍历搜索生效"
    );

    // OR 组：图片扩展名（空格写法）。
    let g = service.set_query("*.png | *.jpg", clock);
    assert_eq!(
        rels(&settle(&rx, g)),
        [
            r"cover.png",
            r"src\cover.PNG",
            r"src\thumb.jpg",
            r"thumb.jpg",
        ]
    );
    // 紧凑写法等价。
    let g = service.set_query("*.png|*.jpg", clock);
    let compact = rels(&settle(&rx, g));
    let g = service.set_query("*.png | *.jpg", clock);
    assert_eq!(compact, rels(&settle(&rx, g)));

    // 名称 OR 组 + 排除。
    let g = service.set_query("helper | notes !*.log", clock);
    assert_eq!(rels(&settle(&rx, g)), [r"notes.md", r"src\helper.rs"]);

    // 既有过滤器 + path + 排除组合。
    let g = service.set_query(r"ext:png;rs path:src !*.tmp", clock);
    assert_eq!(
        rels(&settle(&rx, g)),
        [
            r"src\app_1.rs",
            r"src\app_2.rs",
            r"src\app_debug.rs",
            r"src\cover.PNG",
            r"src\deep\app_3.rs",
            r"src\helper.rs",
        ],
        "ext:png;rs 与 path:src 组合后只应留下 src 下的 png/rs 项"
    );

    // path: 的大小写与 / 归一化在遍历路径上一致。
    let g = service.set_query(r"path:SRC/DEEP app", clock);
    assert_eq!(rels(&settle(&rx, g)), [r"src\deep\app_3.rs"]);

    // 正则：仅匹配名称、默认忽略大小写、可叠加路径与排除。
    let g = service.set_query(r"regex:^app_\d+\.rs$ !path:target", clock);
    assert_eq!(
        rels(&settle(&rx, g)),
        [r"src\app_1.rs", r"src\app_2.rs", r"src\deep\app_3.rs"]
    );
}

#[test]
fn eval_ac05_walk_invalid_regex_has_no_hits_and_recovers_without_stale_results() {
    let (service, rx) = start_fixture();
    let root = std::path::PathBuf::from(r"C:\p");
    let clock = Clock::default();

    let g = service.start(root, false, "regex:[unclosed", clock);
    let bad = settle(&rx, g);
    assert!(
        bad.hits.is_empty(),
        "非法正则不应放出任何命中：{:?}",
        rels(&bad)
    );
    assert!(!bad.searching);

    // 修改为有效查询后必须刷新，不能保留上一轮结果或卡在错误状态。
    let g = service.set_query("app_1", clock);
    assert_eq!(rels(&settle(&rx, g)), [r"src\app_1.rs"]);

    // 再次输入空查询：不得显示上一轮命中。
    let g = service.set_query("", clock);
    assert!(rels(&settle(&rx, g)).is_empty());
}

#[test]
fn eval_ac05_walk_no_path_filter_is_unaffected_by_path_terms_in_name() {
    let (service, rx) = start_fixture();
    let root = std::path::PathBuf::from(r"C:\p");
    let clock = Clock::default();

    // 普通名称查询里的 src 文本不应被当成路径过滤：只命中名为 src 的目录本身，
    // 而不是它下面的所有子项（与上游既有用例 walks_subfolders_and_ranks_by_fuzzy_score 一致）。
    let g = service.start(root, false, "src", clock);
    let found = settle(&rx, g);
    assert_eq!(
        rels(&found),
        ["src"],
        "名称 src 只应命中目录 src，不应展开为路径条件"
    );
}

#[test]
fn eval_ac05_walk_filters_without_name_return_only_matching_items() {
    let (service, rx) = start_fixture();
    let root = std::path::PathBuf::from(r"C:\p");
    let clock = Clock::default();

    // 过滤条件本身（无名称词）就把结果限制到子目录以下；AC-05.C1/C2。
    let g = service.start(root, false, r"path:src !*.log !ext:tmp;bak !*_old*", clock);
    let found = settle(&rx, g);
    let found = rels(&found);
    for excluded in [
        r"src\notes.log",
        r"src\archive.tmp",
        r"src\data.bak",
        r"src\report_old.docx",
    ] {
        assert!(!found.iter().any(|r| r == excluded), "{excluded} 应被排除");
    }
    for kept in [
        r"src\report.docx",
        r"src\report-2026.pdf",
        r"src\draft_report.txt",
        r"src\app_1.rs",
    ] {
        assert!(
            found.iter().any(|r| r == kept),
            "{kept} 应出现；实际 {found:?}"
        );
    }
    assert!(
        found.iter().all(|r| r == "src" || r.starts_with(r"src\")),
        "path:src 外不应有命中（src 目录本身满足路径子串）：{found:?}"
    );
}
