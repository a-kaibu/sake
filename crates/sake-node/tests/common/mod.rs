//! Node のホストの試験 (node.rs と mac.rs) が共に使う、sake_node.wasm の作り直しと node/run.mjs の実行。

use std::path::{Path, PathBuf};
use std::process::Command;

pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn wasm() -> PathBuf {
    // sake-ci test は、同じコミットから作った一つを nextest の各プロセスに渡す。
    // cargo test と変異試験は、これまで通り今の作業木を cargo に確かめさせる。
    if let Some(path) = std::env::var_os("SAKE_TEST_WASM") {
        let path = PathBuf::from(path);
        assert!(path.is_absolute() && path.is_file(), "{} が無い", path.display());
        return path;
    }
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(cargo)
        .current_dir(repository())
        .args(["build", "-q", "--locked", "-p", "sake-node", "--target", "wasm32-unknown-unknown", "--release"])
        .status()
        .unwrap();
    assert!(status.success(), "sake_node.wasm を作れない ({status})。rustup target add wasm32-unknown-unknown が要る");
    let path = repository().join("target/wasm32-unknown-unknown/release/sake_node.wasm");
    assert!(path.exists(), "{} が無い", path.display());
    path
}

/// 実行の結果: 終了コード、標準出力、測った値。
pub struct Ran {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub metrics: String,
}

/// golden を測った CI の Windows と同じ ANSI コードページ。
pub const WESTERN: [&str; 2] = ["--codepage", "1252"];

pub fn run_args(dir: &Path, exe: &str, reference: bool, args: &[&str]) -> Ran {
    let metrics = dir.join(format!("{}.{}.json", exe.replace('/', "-"), if reference { "reference" } else { "translated" }));
    let mut command = Command::new("node");
    command.arg(repository().join("node/run.mjs")).arg(wasm()).arg(dir.join(exe)).arg(dir).env("SAKE_METRICS", &metrics);
    if reference {
        command.arg("--reference");
    }
    command.args(args);
    let output = command.output().unwrap();
    // ベンチは台本の終わりを標準エラーへ一行書く。他は何も書かない。
    let stderr = String::from_utf8_lossy(&output.stderr);
    let ended = args.contains(&"--bench") && stderr.starts_with("sake: ベンチの台本が終わった (") && stderr.lines().count() == 1;
    // 上限で止めた Mac のプログラムは、止まった理由を書く。
    let stopped = args.contains(&"--steps") && stderr == "sake: Aborted(StepLimit)\n";
    assert!(output.stderr.is_empty() || ended || stopped, "{exe}: {stderr}");
    Ran { code: output.status.code(), stdout: output.stdout, metrics: std::fs::read_to_string(metrics).unwrap() }
}

/// 測った値の `key` (数)。
pub fn number(metrics: &str, key: &str) -> u64 {
    let line = metrics.lines().find(|line| line.trim_start().starts_with(&format!("\"{key}\":"))).unwrap();
    line.split(':').nth(1).unwrap().trim().trim_end_matches(',').parse().unwrap()
}

pub fn url(path: &Path) -> String {
    format!("file://{}", path.display())
}
