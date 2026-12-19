//! 关键路径基准（INF-P1.6）：启动/插件装载、索引快照搜索、后台任务队列。
//!
//! 均为 `#[ignore]` 手动基准，避免常规测试因机器抖动失败；预算给宽松上限，
//! 日常门禁仍由功能测试覆盖。运行示例：
//! `cargo test -p keyide-platform --lib critical_path -- --ignored --nocapture --test-threads=1`

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use crate::index::{FileIndexEntry, IndexSnapshot, SymbolIndexEntry, TextIndexEntry};
use crate::language::{LineColumn, OutlineKind, TextRange};
use crate::plugin::{Plugin, PluginDescriptor, PluginHost};
use crate::settings::{SettingKey, SettingScope};
use crate::tasks::TaskOutcome;
use crate::vfs::FileType;

use super::fixtures::PluginHarness;

struct BenchPlugin;

impl Plugin for BenchPlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("bench-plugin", "Bench Plugin", "1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        host.register_service(7u32);
        let _ = host
            .application()
            .settings_service()
            .register(&SettingKey::new(
                "bench.enabled",
                "bench",
                SettingScope::Application,
                true,
            ));
    }
}

#[test]
#[ignore = "关键路径基准：cargo test -p keyide-platform --lib critical_path_startup -- --ignored --nocapture"]
fn critical_path_startup_and_plugin_load() {
    const ITERATIONS: usize = 20;
    let start = Instant::now();
    for _ in 0..ITERATIONS {
        let mut harness = PluginHarness::new("startup-bench");
        let report = harness.load(&[&BenchPlugin]);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
    }
    let per_us = start.elapsed().as_micros() / ITERATIONS as u128;
    eprintln!("critical_path_startup_plugin_load_us={per_us}");
    assert!(
        per_us < 200_000,
        "启动+插件装载预算 200ms/次，实测 {per_us}us"
    );
}

#[test]
#[ignore = "关键路径基准：cargo test -p keyide-platform --lib critical_path_search_snapshot -- --ignored --nocapture"]
fn critical_path_index_snapshot_search() {
    const FILES: usize = 50_000;
    let build_start = Instant::now();
    let mut snapshot = IndexSnapshot::new();
    let mut files = BTreeMap::new();
    let mut texts = BTreeMap::new();
    let mut symbols = BTreeMap::new();
    for id in 0..FILES {
        let path = PathBuf::from(format!("pkg{:03}/file_{id:06}.rs", id / 100));
        files.insert(
            path.clone(),
            FileIndexEntry {
                path: path.clone(),
                name: format!("file_{id:06}.rs"),
                file_type: FileType::new("rust"),
                size: 128,
            },
        );
        texts.insert(
            path.clone(),
            TextIndexEntry {
                path: path.clone(),
                line_count: 2,
                word_count: 4,
                words: BTreeMap::from([
                    ("fn".to_string(), vec![LineColumn::new(0, 0)]),
                    (format!("symbol_{id:06}"), vec![LineColumn::new(0, 3)]),
                    (format!("token_{id:06}"), vec![LineColumn::new(0, 21)]),
                ]),
            },
        );
        symbols.insert(
            path.clone(),
            vec![SymbolIndexEntry {
                path,
                name: format!("symbol_{id:06}"),
                detail: None,
                kind: OutlineKind::Function,
                range: TextRange::new(LineColumn::new(0, 0), LineColumn::new(0, 24)),
                selection_range: TextRange::new(LineColumn::new(0, 3), LineColumn::new(0, 17)),
            }],
        );
    }
    snapshot.files = files;
    snapshot.texts = texts;
    snapshot.symbols = symbols;
    let build_ms = build_start.elapsed().as_millis();

    let start = Instant::now();
    let file_hits = snapshot.search_files_scoped("file_049999", 10, |_| true, None);
    let file_us = start.elapsed().as_micros();
    let start = Instant::now();
    let text_hits = snapshot.search_text_scoped("token_025555", 10, |_| true, None);
    let text_us = start.elapsed().as_micros();
    let start = Instant::now();
    let symbol_hits = snapshot.search_symbols_scoped("symbol_033333", 10, |_| true, None);
    let symbol_us = start.elapsed().as_micros();
    assert_eq!(file_hits.len(), 1);
    assert_eq!(text_hits.len(), 1);
    assert_eq!(symbol_hits.len(), 1);
    eprintln!(
        "critical_path_search_snapshot files={FILES} build_ms={build_ms} file_us={file_us} text_us={text_us} symbol_us={symbol_us}"
    );
    assert!(build_ms < 60_000, "50k 快照构建预算 60s，实测 {build_ms}ms");
    assert!(file_us < 500_000 && text_us < 500_000 && symbol_us < 500_000);
}

#[gpui_kit::test]
#[ignore = "关键路径基准：cargo test -p keyide-platform --lib critical_path_task_queue -- --ignored --nocapture"]
fn critical_path_task_queue_spawn_and_complete(cx: &mut gpui_kit::TestAppContext) {
    use crate::tasks::TaskService;

    const TASKS: usize = 100;
    let service = TaskService::new();
    let start = Instant::now();
    let handles = cx.update(|cx| {
        (0..TASKS)
            .map(|index| {
                service.spawn(
                    &crate::test_support::gpui_runtime::runtime(cx),
                    format!("bench-task-{index}"),
                    move |cancel, progress| async move {
                        cancel.check()?;
                        progress.set_stage("bench");
                        progress.set_progress(1, Some(2));
                        cancel.check()?;
                        progress.set_progress(2, Some(2));
                        Ok(index)
                    },
                )
            })
            .collect::<Vec<_>>()
    });
    cx.run_until_parked();
    let total_ms = start.elapsed().as_millis();
    assert_eq!(handles.len(), TASKS);
    for (index, handle) in handles.into_iter().enumerate() {
        assert_eq!(handle.outcome(), Some(TaskOutcome::Done));
        assert_eq!(handle.take_result(), Some(Ok(index)));
        assert_eq!(handle.progress().done, 2);
    }
    eprintln!("critical_path_task_queue tasks={TASKS} total_ms={total_ms}");
    assert!(total_ms < 60_000, "100 任务预算 60s，实测 {total_ms}ms");
}
