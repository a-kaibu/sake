//! 変異試験 (cargo-mutants) を走らせる。

use std::collections::BTreeSet;
use std::process::Command;

use sake_ci::baseline::{self, Failure};
use sake_guestbuild::tool::tell;

/// 変異を一つ挙げたもの (`cargo mutants --list --json` の一件)。
#[derive(serde::Deserialize)]
struct Mutant {
    package: String,
}

/// 一つも試せなかったことを、run の概要と注記に残す。
fn untried(why: &str) -> Result<bool, String> {
    let line = format!("変異を一つも試せなかった: {why}");
    println!("::error::{line}");
    tell("GITHUB_STEP_SUMMARY", &format!("{line}\n"))?;
    Err(line)
}

fn cargo(args: &[String]) -> Result<std::process::Output, String> {
    Command::new("cargo").args(args).output().map_err(|error| format!("cargo: {error}"))
}

/// cargo-mutants 27.1.0 は --in-diff に変異が無い三つの場合、JSON を書く前に INFO を出して成功で終わる。
/// それ以外の空の出力や、壊れた JSON を空の一覧に読み替えない。
fn empty_diff_list(success: bool, arguments: &[&str], stdout: &[u8], stderr: &[u8]) -> bool {
    success
        && stdout.is_empty()
        && arguments.iter().any(|arg| *arg == "--in-diff" || arg.starts_with("--in-diff="))
        && std::str::from_utf8(stderr).is_ok_and(|log| {
            log.lines().any(|line| {
                let line = line.trim_start();
                let message = line.strip_prefix("INFO ").or_else(|| line.strip_prefix("\x1b[32m INFO\x1b[0m "));
                matches!(message, Some("Diff file is empty" | "Diff changes no Rust source files" | "No mutants to filter"))
            })
        })
}

/// `arguments` を付けた cargo-mutants を走らせる。変異の無い木で落ちる試験があれば、外して変異を試し、赤にする。
pub fn run(arguments: &[&str]) -> Result<bool, String> {
    let words = |head: &[&str], tail: &[&str]| head.iter().chain(tail).map(|word| (*word).to_owned()).collect::<Vec<String>>();
    let listed = cargo(&words(&["mutants", "--list", "--json"], arguments))?;
    let empty = empty_diff_list(listed.status.success(), arguments, &listed.stdout, &listed.stderr);
    if !listed.status.success() {
        return untried(&String::from_utf8_lossy(&listed.stderr));
    }
    let json: &[u8] = if empty { b"[]" } else { &listed.stdout };
    let mutants: Vec<Mutant> = serde_json::from_slice(json).map_err(|error| format!("変異の一覧: {error}"))?;
    let packages: BTreeSet<String> = mutants.into_iter().map(|mutant| mutant.package).collect();
    if packages.is_empty() {
        println!("試す変異が無い");
        return Ok(true);
    }
    let mut base = words(&["nextest", "run", "--profile", "mutants", "--no-fail-fast", "--no-tests=pass", "--color", "never"], &[]);
    base.extend(packages.iter().map(|package| format!("--package={package}")));
    let ran = cargo(&base)?;
    let output = String::from_utf8_lossy(&ran.stderr);
    print!("{output}{}", String::from_utf8_lossy(&ran.stdout));
    let failed: BTreeSet<Failure> = baseline::failures(&output);
    if !ran.status.success() && failed.is_empty() {
        return untried("変異の無い木の試験が、ビルドか起動で失敗した (上の出力)");
    }
    // 式は nextest のもの。cargo test で試すと引数の誤りで落ち、全ての変異が捕まえられたように見える。
    let mut tried = words(&["mutants", "--baseline=skip", "--test-tool=nextest"], arguments);
    if !failed.is_empty() {
        tried.extend(words(&["--", "-E"], &[&baseline::without(&failed)]));
    }
    let status = Command::new("cargo").args(&tried).status().map_err(|error| format!("cargo mutants: {error}"))?;
    if failed.is_empty() {
        return Ok(status.success());
    }
    let names: Vec<String> = failed.iter().map(|(binary, test)| format!("{binary} {test}")).collect();
    let line = format!("変異の無い木で落ちる試験 {} 本を外して変異を試した: {}", names.len(), names.join(", "));
    println!("::error::{line}");
    tell("GITHUB_STEP_SUMMARY", &format!("{line}\n"))?;
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_successful_empty_diff_results_are_empty_lists() {
        for message in ["Diff file is empty", "Diff changes no Rust source files", "No mutants to filter"] {
            for prefix in [" INFO ", "\x1b[32m INFO\x1b[0m "] {
                let log = format!("{prefix}{message}\n");
                for args in [&["--in-diff", "day.diff"][..], &["--in-diff=day.diff"][..]] {
                    assert!(empty_diff_list(true, args, b"", log.as_bytes()));
                    assert!(!empty_diff_list(false, args, b"", log.as_bytes()));
                    assert!(!empty_diff_list(true, args, b" ", log.as_bytes()));
                    assert!(!empty_diff_list(true, args, b"{", log.as_bytes()));
                    assert!(!empty_diff_list(true, args, b"[]", log.as_bytes()));
                }
                assert!(!empty_diff_list(true, &[], b"", log.as_bytes()));
            }
        }
        for log in [b"".as_slice(), b"ERROR No mutants to filter", b" INFO No mutants to filter unexpectedly", b" INFO Failed to parse diff", b"\xff"] {
            assert!(!empty_diff_list(true, &["--in-diff", "day.diff"], b"", log));
        }
        assert!(serde_json::from_slice::<Vec<Mutant>>(b"[]").unwrap().is_empty());
        assert_eq!(serde_json::from_slice::<Vec<Mutant>>(br#"[{"package":"sake-ci"}]"#).unwrap().first().unwrap().package, "sake-ci");
        assert!(serde_json::from_slice::<Vec<Mutant>>(b"").is_err());
        assert!(serde_json::from_slice::<Vec<Mutant>>(b"{").is_err());
    }
}
