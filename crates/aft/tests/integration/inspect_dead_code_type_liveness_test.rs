use std::collections::BTreeSet;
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
    callgraph_snapshot: Option<CallgraphSnapshot>,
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
        callgraph_snapshot: callgraph_snapshot.map(Arc::new),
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
        entry_points: entry_points.into_iter().collect::<BTreeSet<_>>(),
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

fn scan(job: InspectJob) -> InspectScanSuccess {
    run_dead_code_scan(&job).outcome.expect("scan succeeds")
}

#[test]
fn inspect_dead_code_keeps_java_interface_live_when_used_as_type() {
    let (_temp_dir, root, paths) = fixture_project(&[
        (
            "src/main/java/demo/Controller.java",
            r#"package demo;

class Controller {
    Response<UserDto> handle(Request<UserId> request) {
        return new Response<>();
    }
}
"#,
        ),
        (
            "src/main/java/demo/UserDto.java",
            "package demo;\ninterface UserDto {}\n",
        ),
        (
            "src/main/java/demo/DeadDto.java",
            "package demo;\ninterface DeadDto {}\n",
        ),
    ]);
    let graph = snapshot(
        paths.clone(),
        vec![
            export(
                &root,
                "src/main/java/demo/Controller.java",
                "Controller",
                "class",
                3,
            ),
            export(
                &root,
                "src/main/java/demo/UserDto.java",
                "UserDto",
                "interface",
                1,
            ),
            export(
                &root,
                "src/main/java/demo/DeadDto.java",
                "DeadDto",
                "interface",
                1,
            ),
        ],
        Vec::new(),
        vec![root.join("src/main/java/demo/Controller.java")],
    );

    let success = scan(job(&root, paths, Some(graph)));
    let dead_symbols = success.aggregate["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["symbol"].as_str().expect("symbol").to_string())
        .collect::<BTreeSet<_>>();

    assert_eq!(success.aggregate["count"], 1, "{:#}", success.aggregate);
    assert!(!dead_symbols.contains("UserDto"));
    assert!(dead_symbols.contains("DeadDto"));
}
