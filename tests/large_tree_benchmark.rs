//! Large-tree benchmark harness.
//!
//! The ignored benchmark builds (or reuses) a deterministic GEDCOM dataset,
//! imports it, and reports timings for the full-tree load path that the GUI
//! uses today. It deliberately does not optimise anything; its job is to
//! provide an honest baseline before large-tree mode is designed.
//!
//! Run the small CI-safe smoke test with `cargo test`.
//!
//! Run the full benchmark with:
//!
//! ```text
//! cargo test --release --test large_tree_benchmark -- --ignored --nocapture
//! ```
//!
//! Environment variables:
//!
//! - `STEMMA_BENCH_DIR`: dataset directory (default `test_data/large_tree_bench`)
//! - `STEMMA_BENCH_PEOPLE`: generated people (default `1400000`)
//! - `STEMMA_BENCH_SEED`: generator seed (default `20240101`)
//! - `STEMMA_BENCH_REUSE`: reuse an existing database instead of re-importing
//! - `STEMMA_BENCH_REGENERATE`: regenerate the GEDCOM before importing
//! - `STEMMA_BENCH_SCENE_LIMIT`: skip the full All scene above this size
//!   (default `250000`)
//! - `STEMMA_BENCH_FULL_SCENE`: force the full All scene at any size
//! - `STEMMA_BENCH_RELATIONSHIP_LIMIT`: build the relationship-to-root column
//!   only up to this size (default `100000`)
//! - `STEMMA_BENCH_RELATIONSHIPS`: force the relationship column on (`1`) or
//!   off (`0`)
//! - `STEMMA_PYTHON`: Python interpreter (default `python3`)

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]

use std::env;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use stemma_flow::db;
use stemma_flow::db::facts::load_person_facts;
use stemma_flow::db::find::find_everywhere;
use stemma_flow::db::people::{load_person_extras, load_vital_dates};
use stemma_flow::db::people_page::{self, PeoplePageRequest, PeopleSort};
use stemma_flow::gedcom::{export_to_gedcom, import_gedcom_with_bases};
use stemma_flow::gui::layout::{build_pedigree_scene, build_scene};
use stemma_flow::gui::watchlist::{self, WatchState};
use stemma_flow::model::descendant_view::descendant_tree;
use stemma_flow::model::people_columns::PeopleColumn;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn python_executable() -> Option<String> {
    let candidate = env::var("STEMMA_PYTHON").unwrap_or_else(|_| "python3".to_string());
    Command::new(&candidate)
        .arg("--version")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|_| candidate)
}

fn generate_gedcom(python: &str, output: &Path, people: usize, seed: u64) {
    let script = repo_root().join("scripts/generate_large_tree.py");
    assert!(
        script.exists(),
        "generator script is missing: {}",
        script.display()
    );
    let status = Command::new(python)
        .arg(&script)
        .arg("--people")
        .arg(people.to_string())
        .arg("--seed")
        .arg(seed.to_string())
        .arg("--output")
        .arg(output)
        .status()
        .expect("failed to start the Python generator");
    assert!(
        status.success(),
        "generator failed with {status} for {} people",
        people
    );
}

fn import_database(db_path: &Path, ged_path: &Path) -> stemma_flow::gedcom::ImportReport {
    let mut conn = db::open_connection(db_path).expect("open benchmark database");
    db::init_db(&conn).expect("initialise benchmark database");
    let file = File::open(ged_path).expect("open benchmark GEDCOM");
    import_gedcom_with_bases(&mut conn, BufReader::new(file), None, None)
        .expect("import benchmark GEDCOM")
}

fn bench_dir() -> PathBuf {
    let dir = env::var_os("STEMMA_BENCH_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo_root().join("test_data").join("large_tree_bench"));
    if dir.is_absolute() {
        dir
    } else {
        repo_root().join(dir)
    }
}

fn env_usize(name: &str, default: usize) -> usize {
    env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn env_u64(name: &str, default: u64) -> u64 {
    env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn env_bool(name: &str, default: bool) -> bool {
    match env::var(name).ok().as_deref() {
        Some("1") | Some("true") | Some("yes") => true,
        Some("0") | Some("false") | Some("no") => false,
        _ => default,
    }
}

fn time<T>(label: &str, work: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let value = work();
    let elapsed: Duration = started.elapsed();
    println!("{label:<48} {:>10.3} s", elapsed.as_secs_f64());
    value
}

#[cfg(target_os = "linux")]
fn status_kb(field: &str) -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix(field) {
            let value = rest.trim().strip_suffix("kB")?.trim();
            return value.parse().ok();
        }
    }
    None
}

#[cfg(not(target_os = "linux"))]
fn status_kb(_field: &str) -> Option<u64> {
    None
}

fn memory_mb(field: &str) -> String {
    status_kb(field)
        .map(|kb| format!("{:.1} MiB", kb as f64 / 1024.0))
        .unwrap_or_else(|| "n/a".to_string())
}

fn file_size(path: &Path) -> u64 {
    fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
}

fn print_memory(label: &str) {
    println!(
        "{label:<48} resident {:>12}  peak {:>12}",
        memory_mb("VmRSS:"),
        memory_mb("VmHWM:")
    );
}

#[test]
fn generator_import_smoke() {
    let Some(python) = python_executable() else {
        eprintln!("skipping generator smoke test: python3 is not available");
        return;
    };
    let dir = tempfile::tempdir().expect("temporary directory");
    let ged_path = dir.path().join("smoke.ged");
    let db_path = dir.path().join("smoke.db");
    generate_gedcom(&python, &ged_path, 500, 7);

    let report = import_database(&db_path, &ged_path);
    assert_eq!(report.people, 500);
    assert_eq!(report.families, 124);
    assert_eq!(report.child_links, 492);

    let conn = db::open_connection(&db_path).expect("open smoke database");
    db::init_db(&conn).expect("initialise smoke database");
    let tree = db::load_family_tree(&conn).expect("load family tree");
    assert_eq!(tree.people.len(), 500);
    assert_eq!(tree.families.len(), 124);
    assert_eq!(tree.child_links.len(), 492);

    let scene = build_scene(&tree, false);
    assert_eq!(scene.nodes.len(), 500);
    assert!(!scene.unions.is_empty());

    let results = find_everywhere(&conn, "Smith", false, 5).expect("find everywhere");
    assert!(!results.is_empty());

    let vitals = load_vital_dates(&conn).expect("load vital dates");
    assert!(vitals.values().all(|vital| vital.birth.is_some()));
    let extras = load_person_extras(&conn).expect("load person extras");
    assert!(!extras.is_empty());

    let gedcom = export_to_gedcom(&conn).expect("export GEDCOM");
    assert!(gedcom.starts_with("0 HEAD\n"));
    assert!(gedcom.contains("0 TRLR\n"));
}

#[test]
#[ignore = "large-tree performance benchmark"]
fn benchmark_large_tree() {
    let people = env_usize("STEMMA_BENCH_PEOPLE", 1_400_000);
    let seed = env_u64("STEMMA_BENCH_SEED", 20_240_101);
    let dir = bench_dir();
    fs::create_dir_all(&dir).expect("create benchmark directory");
    let stem = format!("tree_{people}_{seed}");
    let ged_path = dir.join(format!("{stem}.ged"));
    let db_path = dir.join(format!("{stem}.db"));
    let reuse = env::var_os("STEMMA_BENCH_REUSE").is_some();

    println!("dataset directory: {}", dir.display());
    println!("people: {people}, seed: {seed}");

    if !reuse && (env::var_os("STEMMA_BENCH_REGENERATE").is_some() || !ged_path.exists()) {
        let python = python_executable()
            .expect("python3 (or STEMMA_PYTHON) is required to generate the dataset");
        println!("generating {}", ged_path.display());
        generate_gedcom(&python, &ged_path, people, seed);
    }
    if !ged_path.exists() {
        panic!("dataset is missing: {}", ged_path.display());
    }

    let needs_import = !reuse || !db_path.exists();
    if needs_import {
        for suffix in ["", "-wal", "-shm"] {
            let _ = fs::remove_file(format!("{}{suffix}", db_path.display()));
        }
    }

    let mut conn = db::open_connection(&db_path).expect("open benchmark database");
    db::init_db(&conn).expect("initialise benchmark database");

    let report = if needs_import {
        let file = File::open(&ged_path).expect("open benchmark GEDCOM");
        let report = time("import GEDCOM", || {
            import_gedcom_with_bases(&mut conn, BufReader::new(file), None, None)
                .expect("import benchmark GEDCOM")
        });
        println!(
            "  imported people={} families={} child_links={} events={} citations={} warnings={}",
            report.people,
            report.families,
            report.child_links,
            report.events,
            report.citations,
            report.warnings.len()
        );
        print_memory("after import");
        report
    } else {
        println!("reusing existing database {}", db_path.display());
        stemma_flow::gedcom::ImportReport::default()
    };

    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
        .expect("checkpoint benchmark database");
    let main_size = file_size(&db_path);
    let wal_size = file_size(&db_path.with_extension("db-wal"));
    println!(
        "database size: main {:.1} MiB, WAL {:.1} MiB",
        main_size as f64 / 1_048_576.0,
        wal_size as f64 / 1_048_576.0
    );

    let count: i64 = time("open + init_db + count people", || {
        let check = db::open_connection(&db_path).expect("reopen benchmark database");
        db::init_db(&check).expect("init_db on reopen");
        check
            .query_row("SELECT COUNT(*) FROM people", [], |row| row.get(0))
            .expect("count people")
    });
    println!("  people counted: {count}");
    if needs_import {
        assert_eq!(count as usize, report.people);
    }

    let tree = time("load_family_tree", || {
        db::load_family_tree(&conn).expect("load family tree")
    });
    println!(
        "  loaded people={} families={} child_links={}",
        tree.people.len(),
        tree.families.len(),
        tree.child_links.len()
    );

    let dates = time("load_vital_dates", || {
        load_vital_dates(&conn).expect("load vital dates")
    });
    let extras = time("load_person_extras", || {
        load_person_extras(&conn).expect("load person extras")
    });
    let facts = time("load_person_facts", || {
        load_person_facts(&conn, false).expect("load person facts")
    });
    println!(
        "  vitals={} extras={} fact_groups={}",
        dates.len(),
        extras.len(),
        facts.len()
    );
    print_memory("after full data load");

    let root_id = tree.people.first().map(|person| person.id.clone());
    let relationship_limit = env_usize("STEMMA_BENCH_RELATIONSHIP_LIMIT", 100_000);
    let include_relationships = env_bool(
        "STEMMA_BENCH_RELATIONSHIPS",
        tree.people.len() <= relationship_limit,
    );
    if !include_relationships {
        println!(
            "build people rows: relationship column skipped ({} people > {}); \
             set STEMMA_BENCH_RELATIONSHIPS=1 to force",
            tree.people.len(),
            relationship_limit
        );
    }
    let rows = time("build people rows", || {
        watchlist::rows(
            &tree,
            &dates,
            &extras,
            &facts,
            root_id.as_deref(),
            false,
            include_relationships,
        )
    });
    println!("  rows={}", rows.len());
    print_memory("after people rows");

    let mut watch = WatchState::default();
    let visible = time("people view: no filter", || watch.visible(&rows));
    println!("  visible={}", visible.len());
    drop(visible);

    watch.filter = "Smith".to_string();
    watch.mark_dirty();
    let visible = time("people view: filter Smith", || watch.visible(&rows));
    println!("  visible={}", visible.len());
    drop(visible);

    watch.filter.clear();
    watch.mark_dirty();
    watch.toggle_sort(PeopleColumn::Surname);
    let visible = time("people view: sort surname", || watch.visible(&rows));
    println!("  visible={}", visible.len());
    drop(visible);

    watch.toggle_sort(PeopleColumn::BirthDate);
    let visible = time("people view: sort birth date", || watch.visible(&rows));
    println!("  visible={}", visible.len());
    drop(visible);

    let page_request = PeoplePageRequest {
        filter: String::new(),
        sort: PeopleSort::Surname,
        ascending: true,
        after: None,
        limit: 100,
    };
    let page = time("people page: first 100 by surname", || {
        people_page::load_people_page(&conn, &page_request).expect("load first page")
    });
    println!(
        "  total={} rows={} next={}",
        page.total,
        page.people.len(),
        page.next.is_some()
    );
    if page.next.is_some() {
        let next_request = PeoplePageRequest {
            after: page.next.clone(),
            ..page_request.clone()
        };
        let next_page = time("people page: next 100 by surname", || {
            people_page::load_people_page(&conn, &next_request).expect("load next page")
        });
        println!(
            "  total={} rows={} next={}",
            next_page.total,
            next_page.people.len(),
            next_page.next.is_some()
        );
    }
    let filtered_request = PeoplePageRequest {
        filter: "Smith".to_string(),
        ..page_request.clone()
    };
    let filtered_page = time("people page: filter Smith", || {
        people_page::load_people_page(&conn, &filtered_request).expect("load filtered page")
    });
    println!(
        "  total={} rows={}",
        filtered_page.total,
        filtered_page.people.len()
    );

    let results = time("find everywhere: Smith", || {
        find_everywhere(&conn, "Smith", false, 25).expect("find everywhere")
    });
    println!("  hits={}", results.total());

    let scene_limit = env_usize("STEMMA_BENCH_SCENE_LIMIT", 250_000);
    if env::var_os("STEMMA_BENCH_FULL_SCENE").is_some() || tree.people.len() <= scene_limit {
        let scene = time("build all-tree scene", || build_scene(&tree, false));
        println!(
            "  nodes={} unions={} bounds={:?}",
            scene.nodes.len(),
            scene.unions.len(),
            scene.bounds
        );
        drop(scene);
        print_memory("after all-tree scene");
    } else {
        println!(
            "build all-tree scene: skipped ({} people > {}); \
             set STEMMA_BENCH_FULL_SCENE=1 to force",
            tree.people.len(),
            scene_limit
        );
    }

    if let Some(pedigree_root) = tree.people.get(tree.people.len() / 2) {
        let scene = time("build pedigree scene: 6 generations", || {
            build_pedigree_scene(&tree, &pedigree_root.id, 6, false)
        });
        println!(
            "  nodes={} unions={}",
            scene.nodes.len(),
            scene.unions.len()
        );
        drop(scene);
    }

    if let Some(founder) = tree.people.first() {
        let subtree = time("extract descendant tree: 6 generations", || {
            descendant_tree(&tree, &founder.id, 6)
        });
        println!(
            "  subtree people={} families={} links={}",
            subtree.people.len(),
            subtree.families.len(),
            subtree.child_links.len()
        );
        let scene = time("build descendant scene", || build_scene(&subtree, false));
        println!(
            "  nodes={} unions={}",
            scene.nodes.len(),
            scene.unions.len()
        );
        drop(scene);
        drop(subtree);
    }

    drop(rows);
    drop(tree);
    drop(dates);
    drop(extras);
    drop(facts);
    print_memory("before export");

    let gedcom = time("export GEDCOM", || {
        export_to_gedcom(&conn).expect("export GEDCOM")
    });
    println!(
        "  exported bytes={} ({:.1} MiB)",
        gedcom.len(),
        gedcom.len() as f64 / 1_048_576.0
    );
    drop(gedcom);
    print_memory("after export");
}
