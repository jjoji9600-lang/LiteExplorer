// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Tests of queries: cancelling and narrowing.

use super::*;
use crate::index_query::{BestBy, NameMatch, Wanted};
use crate::index_service::search::{can_narrow, can_store, refines};

/// A cancelled query returns nothing instead of partial results.
#[test]
#[cfg_attr(not(windows), ignore = "written with Windows paths")]
fn cancelled_searches_return_nothing() {
    let fs = FakeFs::new();
    fs.insert_dir(
        r"C:\a",
        vec![Entry::new("report.docx", EntryKind::File, 1, None, 0)],
    );
    let svc = IndexService::start(fs, opts(None), || {});
    wait("built", || ready(&svc));
    let run = |cancel: bool| {
        svc.search_until(
            "report",
            Clock::default(),
            NameMatch::Any,
            10,
            false,
            &AtomicBool::new(cancel),
        )
        .map(|hits| hits.len())
    };
    assert_eq!(run(false), Some(1));
    assert_eq!(run(true), None);
}

/// Narrowing while typing (#396): a similar search never searches within an exact one's
/// matches (that would miss names with the letters spread out), while an exact search can
/// search within a similar one's (it keeps every fuzzy match, exact names included).
#[test]
#[cfg_attr(not(windows), ignore = "written with Windows paths")]
fn similar_searches_dont_narrow_from_exact_ones() {
    let fs = FakeFs::new();
    fs.insert_dir(
        r"C:\a",
        vec![
            Entry::new("report.txt", EntryKind::File, 1, None, 0),
            Entry::new("r_e_p_o_r_t.txt", EntryKind::File, 1, None, 0),
        ],
    );
    let svc = IndexService::start(fs, opts(None), || {});
    wait("built", || ready(&svc));
    let run = |input: &str, names: NameMatch| {
        let cancel = AtomicBool::new(false);
        let hits = svc.search_until(input, Clock::default(), names, 10, false, &cancel);
        let mut found: Vec<String> = hits
            .unwrap_or_default()
            .iter()
            .filter_map(|h| Some(h.path.file_name()?.to_string_lossy().into_owned()))
            .collect();
        found.sort();
        found
    };
    assert_eq!(run("repo", NameMatch::Exact), ["report.txt"]);
    assert_eq!(run("report", NameMatch::Similar), ["r_e_p_o_r_t.txt"]);
    assert_eq!(run("report.", NameMatch::Exact), ["report.txt"]);
    assert_eq!(run("report.t", NameMatch::Similar), ["r_e_p_o_r_t.txt"]);
}

/// D#1496: more match than are listed. In the order of their dates or sizes, those at its top are
/// the ones that come, however well their names match; also narrowed, and among later changes.
#[test]
#[cfg_attr(not(windows), ignore = "written with Windows paths")]
fn the_hits_are_picked_by_what_they_are_listed_by() {
    let day = |days: u64| std::time::UNIX_EPOCH + Duration::from_secs(days * 86_400);
    let song = |name: &str, size: u64, days: u64| {
        Entry::new(name, EntryKind::File, size, Some(day(days)), 0)
    };
    let fs = FakeFs::new();
    fs.insert_dir(
        r"C:\a",
        vec![
            song("a.mp3", 5, 100),
            song("b.mp3", 1 << 40, 200),
            song("a song with a long name.mp3", 7, 900),
            song("another song with a long name.mp3", 6, 800),
        ],
    );
    let svc = IndexService::start(Arc::clone(&fs) as Arc<dyn Fs>, opts(None), || {});
    wait("built", || ready(&svc));
    let run = |input: &str, best: BestBy| {
        let wanted = Wanted {
            names: NameMatch::Exact,
            best,
        };
        let cancel = AtomicBool::new(false);
        let hits = svc.search_until(input, Clock::default(), wanted, 2, false, &cancel);
        let hits = hits.unwrap_or_default();
        let name = |h: &crate::index::IndexHit| {
            h.path.file_name().map(|n| n.to_string_lossy().into_owned())
        };
        hits.iter().filter_map(name).collect::<Vec<_>>()
    };
    assert_eq!(run(".mp3", BestBy::Match), ["a.mp3", "b.mp3"]);
    let newest = [
        "a song with a long name.mp3",
        "another song with a long name.mp3",
    ];
    for input in [".mp", ".mp3", "*.mp3"] {
        assert_eq!(run(input, BestBy::Newest), newest, "{input}");
        assert_eq!(run(input, BestBy::Oldest), ["a.mp3", "b.mp3"], "{input}");
        assert_eq!(run(input, BestBy::Largest), ["b.mp3", newest[0]], "{input}");
        assert_eq!(
            run(input, BestBy::Smallest),
            ["a.mp3", newest[1]],
            "{input}"
        );
    }

    fs.add_entry(
        Path::new(r"C:\a"),
        song("the newest of the songs.mp3", 1, 1_000),
    );
    fs.emit(
        Path::new(r"C:\"),
        &crate::fs::WatchEvent::Changed(vec![PathBuf::from(r"C:\a\the newest of the songs.mp3")]),
    );
    wait("the new one", || {
        run(".mp3", BestBy::Newest) == ["the newest of the songs.mp3", newest[0]]
    });
}

#[test]
fn narrowing_only_follows_plain_extensions() {
    assert!(refines("car", "carg"));
    assert!(refines("car ", "car go"));
    assert!(!refines("carg", "car"));
    assert!(!refines("", "a"));
    assert!(!can_store("ca"), "too short");
    assert!(!can_store("cargo t"), "last term too short");
    assert!(can_store("cargo toml"));
    assert!(can_narrow("cargo t"), "can search within cargo results");
    assert!(!can_narrow("ext:rs"));
    assert!(!can_narrow(r"src\main"));
    assert!(!can_narrow("!test"));
}

/// AUD-09 上层验收（P1-1-AC4）：走完整 `IndexService::search_until` 合并路径。单分区 2100 个
/// 更高排名但不满足路径条件的 `C:\data\app_*.txt`，`C:\keep` 下两个目标；服务通过 journal
/// 跟随一次与查询无关的目录改名（delta.has_moves 为真）后，`path:` 与 `!path:` 在浮层上限
/// limit=100 下都必须返回两个目标（远超原 `limit * 20 = 2000` 窗口）。取消时返回 `None`。
#[test]
#[cfg_attr(not(windows), ignore = "written with Windows paths")]
fn moved_delta_path_filters_are_complete_through_the_service() {
    let fs = FakeFs::new();
    let file = |name: &str| Entry::new(name, EntryKind::File, 1, None, 0);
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
    fs.insert_dir(
        r"C:\move",
        vec![
            Entry::new("old", EntryKind::Dir, 0, None, 0),
            Entry::new("other", EntryKind::Dir, 0, None, 0),
        ],
    );
    fs.insert_dir(r"C:\move\old", vec![file("note.txt")]);
    let journal = FakeJournal::new(1);
    // 不落缓存文件：本机测试进程对系统临时目录无写权限，内存日志即可驱动服务自己的变更记录。
    let options = IndexOptions {
        refresh_after: Duration::from_hours(1),
        journal: Some(Arc::clone(&journal) as Arc<dyn Journal>),
        ..opts(None)
    };
    let svc = IndexService::start(Arc::clone(&fs) as Arc<dyn Fs>, options, || {});
    wait("built and following", || ready(&svc) && svc.status().live);
    let expected = vec![
        r"C:\keep\zzzzzzzzzzzzzzzz_keep_app_1.txt".to_owned(),
        r"C:\keep\zzzzzzzzzzzzzzzz_keep_app_2.txt".to_owned(),
    ];
    let run = |input: &str, limit: usize| {
        let cancel = AtomicBool::new(false);
        let mut found: Vec<String> = svc
            .search_until(
                input,
                Clock::default(),
                NameMatch::Any,
                limit,
                false,
                &cancel,
            )
            .expect("uncancelled search completes")
            .into_iter()
            .map(|hit| hit.path.display().to_string())
            .collect();
        found.sort();
        found
    };
    // 前提与无 move 对照：排名靠前的 100 条全是 data 项，路径过滤在小窗口下已正确。
    let top = run("app", 100);
    assert_eq!(top.len(), 100);
    assert!(top.iter().all(|p| p.starts_with(r"C:\data\")));
    assert_eq!(run("path:keep app", 100), expected);
    assert_eq!(run("!path:data app", 100), expected);

    // 无关目录改名：经 journal 由服务自己记入 delta（不是测试直接塞 delta）。
    fs.rename_dir(Path::new(r"C:\move\old"), Path::new(r"C:\move\renamed"));
    journal.push_rename(r"C:\move\old", r"C:\move\renamed");
    wait("move recorded in delta", || {
        svc.shared
            .delta
            .read()
            .as_ref()
            .is_some_and(|delta| delta.has_moves())
    });
    assert_eq!(
        run("path:keep app", 100),
        expected,
        "limit=100 + 2100 个更高排名候选 + 真实 move delta：path: 不得漏报"
    );
    assert_eq!(
        run("!path:data app", 100),
        expected,
        "limit=100 + 2100 个更高排名候选 + 真实 move delta：!path: 不得漏报"
    );

    // 取消：已置位时 search_until 返回 None，不返回部分结果。
    for input in ["path:keep app", "!path:data app", "app"] {
        let cancel = AtomicBool::new(true);
        assert!(
            svc.search_until(input, Clock::default(), NameMatch::Any, 100, false, &cancel)
                .is_none(),
            "取消后不应返回结果：{input}"
        );
    }
}
