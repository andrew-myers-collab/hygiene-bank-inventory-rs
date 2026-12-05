//! Command line tests: exit codes and input errors, run through the real binary.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn tmp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hygiene-rs-cli-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn run_with(base: &[&str], more: &[&str]) -> Run {
    let mut all: Vec<&str> = Vec::new();
    all.extend_from_slice(base);
    all.extend_from_slice(more);
    run(&all)
}

fn run(args: &[&str]) -> Run {
    let out = Command::new(env!("CARGO_BIN_EXE_hygiene")).args(args).output().unwrap();
    Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        stderr: String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n"),
    }
}

#[test]
fn demo_exits_0_with_four_lines() {
    let r = run(&["demo"]);
    assert_eq!(r.code, 0);
    assert_eq!(r.stdout.lines().count(), 4);
    assert!(r.stdout.starts_with("Hygiene bank, today Jun 01, 2026\n"));
}

#[test]
fn exit_codes_of_a_session() {
    let dir = tmp_dir("session");
    let db = dir.join("t.db").to_string_lossy().to_string();
    let base = ["--db", db.as_str(), "--today", "2026-06-01"];
    assert_eq!(run_with(&base, &["init"]).code, 0);
    assert_eq!(run_with(&base, &["receive", "diapers", "--size", "3", "--qty", "3"]).code, 0);
    assert_eq!(run_with(&base, &["give", "H-0001", "diapers", "--size", "3", "--qty", "2"]).code, 0);
    let r = run_with(&base, &["give", "H-0001", "diapers", "--size", "3", "--qty", "1"]);
    assert_eq!(r.code, 1);
    assert!(r.stdout.contains("HYG002") && r.stdout.contains("Allowed: 0"));
    let r = run_with(&base, &["give", "H-0002", "diapers", "--size", "3", "--qty", "5"]);
    assert_eq!(r.code, 1);
    assert!(r.stdout.contains("Allowed: 1"));
    assert_eq!(run_with(&base, &["receive", "gum", "--qty", "1"]).code, 2);
    assert_eq!(run_with(&base, &["adjust", "soap", "--count", "4", "--reason", "recount"]).code, 0);
    assert_eq!(run_with(&base, &["low-stock", "--weeks", "3"]).code, 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn missing_data_folder_is_exit_2() {
    let dir = tmp_dir("missing");
    let db = dir.join("t.db").to_string_lossy().to_string();
    let nope = dir.join("nope").to_string_lossy().to_string();
    let r = run(&["--db", &db, "--data", &nope, "stock"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.starts_with("error: cannot read"), "{}", r.stderr);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn empty_limits_file_is_hyg006() {
    let dir = tmp_dir("empty");
    fs::write(dir.join("catalog.json"), "{\"items\": [{\"name\": \"soap\", \"sizes\": []}]}").unwrap();
    fs::write(dir.join("limits.csv"), "").unwrap();
    let db = dir.join("t.db").to_string_lossy().to_string();
    let data = dir.to_string_lossy().to_string();
    let r = run(&["--db", &db, "--data", &data, "stock"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.starts_with("HYG006 Limits file header must be"), "{}", r.stderr);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bad_catalog_file_is_exit_2() {
    let dir = tmp_dir("badcatalog");
    fs::write(dir.join("catalog.json"), "{\"items\": [").unwrap();
    fs::write(dir.join("limits.csv"), "item,size,max_per_visit,min_days_between,min_stock_packs\n").unwrap();
    let data = dir.to_string_lossy().to_string();
    let r = run(&["--data", &data, "catalog"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.starts_with("error: catalog file"), "{}", r.stderr);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn foreign_store_file_is_exit_2() {
    let dir = tmp_dir("foreign");
    let db = dir.join("t.db");
    fs::write(&db, "not a store\n").unwrap();
    let db = db.to_string_lossy().to_string();
    let r = run(&["--db", &db, "stock"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("is not a store file"), "{}", r.stderr);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bad_values_and_wrong_options_are_exit_2() {
    let dir = tmp_dir("usage");
    let db = dir.join("t.db").to_string_lossy().to_string();
    for args in [
        vec!["--today", "June", "stock"],
        vec!["low-stock", "--weeks", "abc"],
        vec!["stock", "--colour", "red"],
        vec!["frobnicate"],
        vec!["give", "H-0001", "soap"],
        vec!["receive", "soap", "--qty", "0"],
    ] {
        let mut all = vec!["--db", db.as_str()];
        all.extend(args.iter().copied());
        let r = run(&all);
        assert_eq!(r.code, 2, "{:?}", args);
        assert!(!r.stderr.is_empty());
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn help_is_exit_0() {
    let r = run(&["--help"]);
    assert_eq!(r.code, 0);
    assert!(r.stdout.starts_with("usage: hygiene"));
}

#[test]
fn store_keeps_data_between_runs_and_export_writes_files() {
    let dir = tmp_dir("persist");
    let db = dir.join("t.db").to_string_lossy().to_string();
    let out = dir.join("out").to_string_lossy().to_string();
    assert_eq!(run(&["--db", &db, "--today", "2026-06-01", "receive", "soap", "--qty", "10"]).code, 0);
    let r = run(&["--db", &db, "--today", "2026-06-01", "give", "H-0001", "soap", "--qty", "1", "--force-note", "note with\ttab"]);
    assert_eq!(r.code, 0);
    assert!(r.stdout.contains("Override recorded."));
    let r = run(&["--db", &db, "stock"]);
    let line = format!("{:<14}{:<10}{:>6}", "soap", "-", 9);
    assert!(r.stdout.contains(&line), "{}", r.stdout);
    let r = run(&["--db", &db, "--today", "2026-06-01", "export", "--out", &out]);
    assert_eq!(r.code, 0);
    let visits = fs::read_to_string(dir.join("out").join("visits.csv")).unwrap();
    assert!(visits.contains("H-0001,soap,,1,1,note with\ttab"), "{}", visits);
    let _ = fs::remove_dir_all(&dir);
}
