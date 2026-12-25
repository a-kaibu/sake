//! 週次の報告 (scripts/ci/weekly-report.sh) を、作った shard の結果で走らせる: 全ての shard が揃い、
//! 変異を試し、何も残らなければ黙って 0 で終わり、欠けた shard・空の結果・番号の違う manifest・
//! ジョブの失敗・台帳に無い生き残った変異・台帳にあるのに捕まった変異・守る関数の変異試験の失敗・Arm の公式のモデルとの違いはどれも報告して
//! 1 で終わる。

use std::path::Path;
use std::process::Command;

use sake_harness::Scratch;

const SHARDS: u32 = 4;

/// shard ごとの (manifest の中身、台帳に無い生き残った変異)。manifest が無い shard は `None`。
/// `stale` は最初の shard の、台帳にあるのに捕まった変異。
fn results(name: &str, shards: &[(Option<String>, &str)], stale: &str) -> std::io::Result<Scratch> {
    let dir = Scratch::new(&format!("weekly-{name}"))?;
    for (index, (manifest, missed)) in shards.iter().enumerate() {
        let shard = dir.join(format!("mutants-{index}"));
        std::fs::create_dir_all(&shard)?;
        std::fs::write(shard.join("missed.txt"), missed)?;
        std::fs::write(shard.join("timeout.txt"), "")?;
        std::fs::write(shard.join("stale.txt"), if index == 0 { stale } else { "" })?;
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
fn report(dir: &Scratch, fuzz: &str, mutants: &str, guards: &str, arm64: &str) -> std::io::Result<(Option<i32>, String)> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/ci/weekly-report.sh");
    let output = Command::new("sh")
        .arg(script)
        .arg(dir.path())
        .arg(SHARDS.to_string())
        .env("WEEKLY_DRY_RUN", "1")
        .env("FUZZ_RESULT", fuzz)
        .env("MUTANTS_RESULT", mutants)
        .env("GUARDS_RESULT", guards)
        .env("ARM64_RESULT", arm64)
        .output()?;
    Ok((output.status.code(), String::from_utf8_lossy(&output.stdout).into_owned()))
}

#[test]
fn a_complete_clean_week_reports_nothing() {
    let (code, out) = report(&results("clean", &complete(), "").unwrap(), "success", "success", "success", "success").unwrap();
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
    for (name, shards, stale, fuzz, mutants, guards, arm64, wanted) in [
        ("missing", missing, "", "success", "success", "success", "success", "結果の揃わない shard: 3"),
        ("manifest", no_manifest, "", "success", "success", "success", "success", "結果の揃わない shard: 1"),
        ("wrong", wrong, "", "success", "success", "success", "success", "結果の揃わない shard: 2"),
        ("empty", empty, "", "success", "success", "success", "success", "試した変異が 0 件"),
        ("survived", survived, "", "success", "success", "success", "success", "台帳に無い生き残った変異 (1 件)"),
        ("stale", complete(), "crates/sake/src/run/mod.rs\treplace x with y\n", "success", "success", "success", "success", "台帳にあるのに捕まった変異 (1 件)"),
        ("guards", complete(), "", "success", "success", "failure", "success", "結果: failure (docs/guards.toml"),
        ("fuzz", complete(), "", "failure", "success", "success", "success", "結果: failure (失敗なら"),
        ("arm64", complete(), "", "success", "success", "success", "failure", "結果: failure (sake-arm64"),
        ("mutants", complete(), "", "success", "cancelled", "success", "success", "変異試験のジョブの結果: cancelled"),
    ] {
        let (code, out) = report(&results(name, &shards, stale).unwrap(), fuzz, mutants, guards, arm64).unwrap();
        assert_eq!(code, Some(1), "{name}: {out}");
        assert!(out.contains(wanted), "{name}: `{wanted}` が無い:\n{out}");
    }
}
