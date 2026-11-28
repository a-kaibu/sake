//! 週次の報告 (scripts/ci/weekly-report.sh) を、作った shard の結果で走らせる: 全ての shard が揃い、
//! 変異を試し、何も残らなければ黙って 0 で終わり、欠けた shard・空の結果・番号の違う manifest・
//! ジョブの失敗・生き残った変異はどれも報告して 1 で終わる。

use std::path::{Path, PathBuf};
use std::process::Command;

const SHARDS: u32 = 4;

/// shard ごとの (manifest の中身、生き残った変異)。manifest が無い shard は `None`。
fn results(name: &str, shards: &[(Option<String>, &str)]) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("sake-weekly-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (index, (manifest, missed)) in shards.iter().enumerate() {
        let shard = dir.join(format!("mutants-{index}"));
        std::fs::create_dir_all(&shard)?;
        std::fs::write(shard.join("missed.txt"), missed)?;
        std::fs::write(shard.join("timeout.txt"), "")?;
        if let Some(manifest) = manifest {
            std::fs::write(shard.join("manifest.txt"), manifest)?;
        }
    }
    Ok(dir)
}

fn complete() -> Vec<(Option<String>, &'static str)> {
    (0..SHARDS).map(|index| (Some(format!("{index} {SHARDS} 10\n")), "")).collect()
}

/// 報告を走らせ、(終了コード、標準出力)。
fn report(dir: &Path, fuzz: &str, mutants: &str) -> std::io::Result<(Option<i32>, String)> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/ci/weekly-report.sh");
    let output = Command::new("sh")
        .arg(script)
        .arg(dir)
        .arg(SHARDS.to_string())
        .env("WEEKLY_DRY_RUN", "1")
        .env("FUZZ_RESULT", fuzz)
        .env("MUTANTS_RESULT", mutants)
        .output()?;
    std::fs::remove_dir_all(dir)?;
    Ok((output.status.code(), String::from_utf8_lossy(&output.stdout).into_owned()))
}

#[test]
fn a_complete_clean_week_reports_nothing() {
    let (code, out) = report(&results("clean", &complete()).unwrap(), "success", "success").unwrap();
    assert_eq!(code, Some(0), "{out}");
    assert!(out.contains("変異 40 件を試し"), "{out}");
}

#[test]
fn missing_empty_or_failed_results_are_reported() {
    let mut missing = complete();
    missing.pop();
    let mut no_manifest = complete();
    no_manifest[1].0 = None;
    let mut wrong = complete();
    wrong[2].0 = Some(format!("3 {SHARDS} 10\n"));
    let empty: Vec<_> = (0..SHARDS).map(|index| (Some(format!("{index} {SHARDS} 0\n")), "")).collect();
    let mut survived = complete();
    survived[0].1 = "crates/sake/src/run/mod.rs:1: replace x with y\n";
    for (name, shards, fuzz, mutants, wanted) in [
        ("missing", missing, "success", "success", "結果の揃わない shard: 3"),
        ("manifest", no_manifest, "success", "success", "結果の揃わない shard: 1"),
        ("wrong", wrong, "success", "success", "結果の揃わない shard: 2"),
        ("empty", empty, "success", "success", "試した変異が 0 件"),
        ("survived", survived, "success", "success", "生き残った変異 (1 件)"),
        ("fuzz", complete(), "failure", "success", "結果: failure"),
        ("mutants", complete(), "success", "cancelled", "変異試験のジョブの結果: cancelled"),
    ] {
        let (code, out) = report(&results(name, &shards).unwrap(), fuzz, mutants).unwrap();
        assert_eq!(code, Some(1), "{name}: {out}");
        assert!(out.contains(wanted), "{name}: `{wanted}` が無い:\n{out}");
    }
}
