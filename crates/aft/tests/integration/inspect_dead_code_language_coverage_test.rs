use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use aft::config::Config;
use aft::inspect::scanners::dead_code::run_dead_code_scan;
use aft::inspect::{
    CallgraphExport, CallgraphOutboundCall, CallgraphSnapshot, InspectCategory, InspectJob,
    InspectScanSuccess, JobKey,
};
use aft::parser::SymbolCache;

struct LanguageFixture {
    name: &'static str,
    relative: &'static str,
    source: &'static str,
    entry_symbol: &'static str,
    live_symbol: &'static str,
    dead_symbol: &'static str,
    kind: &'static str,
}

fn fixture_project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf, Vec<PathBuf>) {
    let temp_dir = tempfile::tempdir().expect("tempdir");
    let root = temp_dir.path().join("project");
    fs::create_dir_all(&root).expect("create project root");

    let paths = files
        .iter()
        .map(|(relative, contents)| {
            let path = root.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create parent");
            }
            fs::write(&path, contents).expect("write fixture file");
            path
        })
        .collect::<Vec<_>>();

    (temp_dir, root, paths)
}

fn job(
    root: &Path,
    scope_files: Vec<PathBuf>,
    callgraph_snapshot: CallgraphSnapshot,
) -> InspectJob {
    InspectJob {
        job_id: 1,
        key: JobKey::for_project_category(InspectCategory::DeadCode),
        category: InspectCategory::DeadCode,
        scope_files,
        project_root: root.to_path_buf(),
        inspect_dir: root.join(".aft-cache").join("inspect"),
        config: Arc::new(Config {
            project_root: Some(root.to_path_buf()),
            ..Config::default()
        }),
        symbol_cache: Arc::new(RwLock::new(SymbolCache::new())),
        callgraph_snapshot: Some(Arc::new(callgraph_snapshot)),
    }
}

fn snapshot(
    files: Vec<PathBuf>,
    exported_symbols: Vec<CallgraphExport>,
    outbound_calls: Vec<CallgraphOutboundCall>,
    entry_points: Vec<PathBuf>,
) -> CallgraphSnapshot {
    CallgraphSnapshot {
        generated_at: None,
        files,
        exported_symbols,
        outbound_calls,
        entry_points: entry_points.into_iter().collect(),
    }
}

fn export(root: &Path, file: &str, symbol: &str, kind: &str, line: u32) -> CallgraphExport {
    CallgraphExport {
        file: root.join(file),
        symbol: symbol.to_string(),
        kind: kind.to_string(),
        line,
    }
}

fn outbound(
    root: &Path,
    caller_file: &str,
    caller_symbol: &str,
    target_file: &str,
    target_symbol: &str,
    line: u32,
) -> CallgraphOutboundCall {
    CallgraphOutboundCall {
        caller_file: root.join(caller_file),
        caller_symbol: caller_symbol.to_string(),
        target: format!("{}::{}", root.join(target_file).display(), target_symbol),
        line,
    }
}

fn scan(job: InspectJob) -> InspectScanSuccess {
    run_dead_code_scan(&job).outcome.expect("scan succeeds")
}

#[test]
fn inspect_dead_code_reports_dead_exports_across_core_languages() {
    let fixtures = [
        LanguageFixture {
            name: "typescript",
            relative: "src/sample.ts",
            source: "export function main() { return live(); }\nexport function live() { return 1; }\nexport function dead() { return 2; }\n",
            entry_symbol: "main",
            live_symbol: "live",
            dead_symbol: "dead",
            kind: "function",
        },
        LanguageFixture {
            name: "javascript",
            relative: "src/sample.js",
            source: "export function main() { return live(); }\nexport function live() { return 1; }\nexport function dead() { return 2; }\n",
            entry_symbol: "main",
            live_symbol: "live",
            dead_symbol: "dead",
            kind: "function",
        },
        LanguageFixture {
            name: "python",
            relative: "src/sample.py",
            source: "def main():\n    return live()\n\ndef live():\n    return 1\n\ndef dead():\n    return 2\n",
            entry_symbol: "main",
            live_symbol: "live",
            dead_symbol: "dead",
            kind: "function",
        },
        LanguageFixture {
            name: "rust",
            relative: "src/sample.rs",
            source: "pub fn main() { live(); }\npub fn live() {}\npub fn dead() {}\n",
            entry_symbol: "main",
            live_symbol: "live",
            dead_symbol: "dead",
            kind: "function",
        },
        LanguageFixture {
            name: "go",
            relative: "src/sample.go",
            source: "package sample\n\nfunc main() { live() }\nfunc live() int { return 1 }\nfunc dead() int { return 2 }\n",
            entry_symbol: "main",
            live_symbol: "live",
            dead_symbol: "dead",
            kind: "function",
        },
        LanguageFixture {
            name: "java",
            relative: "src/Sample.java",
            source: "class Sample {\n  void main() { live(); }\n  void live() {}\n  void dead() {}\n}\n",
            entry_symbol: "main",
            live_symbol: "Sample.live",
            dead_symbol: "Sample.dead",
            kind: "method",
        },
    ];

    for fixture in fixtures {
        let (_temp_dir, root, paths) = fixture_project(&[(fixture.relative, fixture.source)]);
        let graph = snapshot(
            paths.clone(),
            vec![
                export(
                    &root,
                    fixture.relative,
                    fixture.entry_symbol,
                    fixture.kind,
                    1,
                ),
                export(
                    &root,
                    fixture.relative,
                    fixture.live_symbol,
                    fixture.kind,
                    2,
                ),
                export(
                    &root,
                    fixture.relative,
                    fixture.dead_symbol,
                    fixture.kind,
                    3,
                ),
            ],
            vec![outbound(
                &root,
                fixture.relative,
                fixture.entry_symbol,
                fixture.relative,
                fixture.live_symbol,
                1,
            )],
            vec![root.join(fixture.relative)],
        );

        let success = scan(job(&root, paths, graph));

        assert_eq!(
            success.aggregate["count"], 1,
            "{} aggregate: {:#}",
            fixture.name, success.aggregate
        );
        assert_eq!(
            success.aggregate["items"][0]["symbol"], fixture.dead_symbol,
            "{} aggregate: {:#}",
            fixture.name, success.aggregate
        );
        assert_eq!(
            success.aggregate["by_language"][fixture.name], 1,
            "{} aggregate: {:#}",
            fixture.name, success.aggregate
        );
    }
}
