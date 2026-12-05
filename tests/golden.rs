//! Golden tests: run the port on each case in golden/ and compare with the output of the original.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Split a command line. Double quotes keep spaces; "" gives an empty argument.
fn split_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut has = false;
    for c in line.chars() {
        if c == '"' {
            quoted = !quoted;
            has = true;
        } else if c.is_whitespace() && !quoted {
            if has {
                out.push(cur.clone());
                cur.clear();
                has = false;
            }
        } else {
            cur.push(c);
            has = true;
        }
    }
    if has {
        out.push(cur);
    }
    out
}

fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// HYG lines stay as they are; any other error text counts as a usage error.
fn stderr_summary(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return Vec::new();
    }
    if lines[0].starts_with("HYG") {
        return lines.iter().map(|l| format!("[stderr] {}", l)).collect();
    }
    vec!["[stderr] usage error".to_string()]
}

fn run_case(name: &str) {
    let case = root().join("golden").join(name);
    let commands = fs::read_to_string(case.join("commands.txt")).unwrap();
    let tmp = std::env::temp_dir().join(format!("hygiene-rs-golden-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let db = tmp.join("t.db").to_string_lossy().to_string();
    let out_dir = tmp.join("out").to_string_lossy().to_string();
    let case_text = case.to_string_lossy().to_string();

    let mut got: Vec<String> = Vec::new();
    for line in commands.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut argv = vec!["--db".to_string(), db.clone()];
        for a in split_line(line) {
            argv.push(a.replace("{case}", &case_text).replace("{out}", &out_dir));
        }
        let result = Command::new(env!("CARGO_BIN_EXE_hygiene")).args(&argv).output().unwrap();
        let stdout = normalize(&String::from_utf8_lossy(&result.stdout))
            .replace(&out_dir, "{out}")
            .replace(&db, "{db}");
        got.push(format!("$ {}", line));
        for l in stdout.lines() {
            got.push(l.to_string());
        }
        got.extend(stderr_summary(&String::from_utf8_lossy(&result.stderr)));
        got.push(format!("[exit] {}", result.status.code().unwrap_or(-1)));
    }

    let expected = normalize(&fs::read_to_string(case.join("expected.txt")).unwrap());
    let want: Vec<&str> = expected.lines().collect();
    for (n, (g, w)) in got.iter().zip(want.iter()).enumerate() {
        assert_eq!(g.as_str(), *w, "case {} line {}", name, n + 1);
    }
    assert_eq!(got.len(), want.len(), "case {}: line count", name);

    let export = case.join("export");
    if export.exists() {
        for entry in fs::read_dir(&export).unwrap() {
            let path = entry.unwrap().path();
            let file = path.file_name().unwrap().to_string_lossy().to_string();
            let want = normalize(&fs::read_to_string(&path).unwrap());
            let got = normalize(&fs::read_to_string(Path::new(&out_dir).join(&file)).unwrap());
            assert_eq!(got, want, "case {} file {}", name, file);
        }
    }
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn golden_clean() {
    run_case("clean");
}

#[test]
fn golden_defects() {
    run_case("defects");
}

#[test]
fn golden_edges() {
    run_case("edges");
}

#[test]
fn golden_custom_data() {
    run_case("custom-data");
}

#[test]
fn golden_demo() {
    run_case("demo");
}

#[test]
fn split_line_keeps_quoted_spaces() {
    assert_eq!(
        split_line("give H-1 \" Diapers \" --force-note \"\""),
        vec!["give".to_string(), "H-1".to_string(), " Diapers ".to_string(), "--force-note".to_string(), String::new()]
    );
}
