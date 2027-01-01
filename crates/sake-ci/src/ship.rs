//! 配る sake_node.wasm (target/wasm32-unknown-unknown/ship/sake_node.wasm) を作って確かめる。
//!
//! 作り方は Cargo.toml の `[profile.ship]` (全体を一つに最適化し、関数の名前とデバッグ情報を外す) と、番号と番地を短く書く
//! `--compress-relocations`。`--compress-relocations` は名前の無い wasm にしか使えないので、release には付けられない。作った後に
//! binaryen の `wasm-opt -Oz` を通す (Ubuntu の binaryen。docs/measurements.md「配る wasm の大きさ」)。

use std::fs;
use std::path::Path;
use std::process::Command;

use sake_ci::wasm::{compressed_size, custom_sections, size_report};
use sake_guestbuild::run;
use sake_guestbuild::tool::{at, tell};

/// 配る wasm を brotli で圧縮した後 (ブラウザが受け取る量) のバイト数の上限。超えたら、上げる前に何が増えたかを調べる
/// (docs/measurements.md「配る wasm の大きさ」)。
const LIMIT: usize = 12_000_000;
const WASM: &str = "target/wasm32-unknown-unknown/ship/sake_node.wasm";
const GUESTS: &str = "target/ship-guest";
/// headless.exe の終了コード (crates/sake-testkit の `HEADLESS_EXIT`)。
const EXIT: i32 = 42;
/// `wasm-opt` の指定。wasm は Rust の wasm32 の標準と `+simd128` の命令を使う (名前の節を外すと、使う命令の一覧も残らないので並べる)。
const OPTIMIZE: [&str; 8] = [
    "-Oz",
    "--enable-simd",
    "--enable-bulk-memory",
    "--enable-sign-ext",
    "--enable-mutable-globals",
    "--enable-nontrapping-float-to-int",
    "--enable-reference-types",
    "--enable-multivalue",
];

/// 作って、実行に使わない節 (名前とデバッグ情報) が無く、圧縮した大きさが上限より小さく、試験のゲスト headless が実機の記録と同じに動くことを確かめる。
pub fn shipped() -> Result<bool, String> {
    let wasm32 = "wasm32-unknown-unknown";
    run(Command::new("rustup").args(["target", "add", wasm32]))?;
    run(Command::new("cargo").args(["rustc", "-p", "sake-node", "--lib", "--target", wasm32, "--profile", "ship", "--locked", "--", "-C", "link-arg=--compress-relocations"]))?;
    let wasm = Path::new(WASM);
    report_size("preopt", fs::read(wasm).map_err(at(wasm)).and_then(|bytes| size_report(&bytes)));
    run(Command::new("wasm-opt").args(OPTIMIZE).args([WASM, "-o", WASM]))?;
    let bytes = fs::read(wasm).map_err(at(wasm))?;
    report_size("postopt", size_report(&bytes));
    let compressed = compressed_size(&bytes)?;
    let line = format!("配る sake_node.wasm: {} バイト、brotli で {compressed} バイト (上限 {LIMIT} バイト)\n", bytes.len());
    print!("{line}");
    tell("GITHUB_STEP_SUMMARY", &line)?;
    let unused: Vec<String> = custom_sections(&bytes)?.into_iter().filter(|name| name.starts_with(".debug") || ["name", "producers"].contains(&name.as_str())).collect();
    if !unused.is_empty() {
        return Err(format!("実行に使わない節が残っている: {}", unused.join(", ")));
    }
    if compressed > LIMIT {
        return Err("配る wasm が上限より大きい".to_owned());
    }
    run(Command::new("cargo").args(["run", "-q", "--locked", "-p", "sake-testkit", "--bin", "sake-guest", "--", GUESTS]))?;
    let ran = Command::new("node").args(["node/run.mjs", WASM, &format!("{GUESTS}/headless.exe"), GUESTS, "--codepage", "1252"]).output().map_err(|error| format!("node: {error}"))?;
    let golden = Path::new("guest/headless.golden");
    if ran.status.code() != Some(EXIT) || ran.stdout != fs::read(golden).map_err(at(golden))? {
        return Err(format!("headless.exe が記録と同じに動かない ({})\n{}", ran.status, String::from_utf8_lossy(&ran.stderr)));
    }
    println!("headless は記録と同じ");
    Ok(true)
}

/// 大きさの診断だけを出す。既存の上限・検査の結果は変えない。
fn report_size(stage: &str, result: Result<String, String>) {
    match result {
        Ok(line) => println!("ship {stage}: {line}"),
        Err(reason) => eprintln!("ship {stage}: 大きさを測れない ({reason})"),
    }
}
