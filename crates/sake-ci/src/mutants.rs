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

/// `arguments` を付けた cargo-mutants を走らせる。変異の無い木で落ちる試験があれば、外して変異を試し、赤にする。
pub fn run(arguments: &[&str]) -> Result<bool, String> {
    let words = |head: &[&str], tail: &[&str]| head.iter().chain(tail).map(|word| (*word).to_owned()).collect::<Vec<String>>();
    let listed = cargo(&words(&["mutants", "--list", "--json"], arguments))?;
    if !listed.status.success() {
        return untried(&String::from_utf8_lossy(&listed.stderr));
    }
    let mutants: Vec<Mutant> = serde_json::from_slice(&listed.stdout).map_err(|error| format!("変異の一覧: {error}"))?;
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
