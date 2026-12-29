//! 性能のゲート: 変更前 (main との分かれ目) と今の木を同じ機械で作って動かし、時間の比・記憶の予算・決まった入力から決まる数を比べる。

use std::path::Path;
use std::process::Command;

use sake_guestbuild::run;
use sake_guestbuild::tool::{output, remove};

use sake_ci::wasm::unfolded_maps;

/// 変更前の作業木。
const BEFORE: &str = "target/bench/before";
/// 変更前の数の表。
const COUNTS: &str = "target/bench/before-counts";
const GUESTS: &str = "target/bench/guest";

/// git の一行の答え。
fn git(args: &[&str]) -> Result<String, String> {
    output(Command::new("git").args(args)).map(|bytes| String::from_utf8_lossy(&bytes).trim().to_owned())
}

/// 変更前を別の作業木に出す。main の上 (main の毎時の run) では一つ前。
fn before() -> Result<(), String> {
    let base = git(&["merge-base", "HEAD", "origin/main"])?;
    let base = if base == git(&["rev-parse", "HEAD"])? { "HEAD^".to_owned() } else { base };
    remove(Path::new(BEFORE))?;
    git(&["worktree", "prune"])?;
    git(&["worktree", "add", "--quiet", "--detach", BEFORE, &base]).map(drop)
}

/// 変更前と今を、同じ作り方で作る (作り方が違うと、前後の比較が設定の差を測る)。順に作る: 機械語を作る段は一つでも CPU を使い切り、二つを並べると CI で
/// 592 秒が 780 秒になった。
fn built(args: &[&str]) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|error| error.to_string())?;
    [BEFORE, "."].iter().try_for_each(|tree| run(Command::new("cargo").arg("build").args(args).args(["--release", "--locked"]).current_dir(tree).env("CARGO_TARGET_DIR", "target").env("RUSTC_WRAPPER", &me)))
}

/// 増えた数を報告だけにする旗。増えるのを認める PR にはラベル perf-increase を付ける (ジョブを再実行すれば読み直す)。main の毎時の run の見るものは合流済み。
fn allowed() -> Result<Option<&'static str>, String> {
    let from = |name: &str| std::env::var(name).unwrap_or_default();
    let number = from("PR_NUMBER");
    let labelled = || output(Command::new("gh").args(["api", &format!("repos/{}/issues/{number}/labels", from("GITHUB_REPOSITORY")), "--jq", ".[].name"])).map(|names| names.split(|byte| *byte == b'\n').any(|name| name == b"perf-increase"));
    Ok((from("SAKE_HOURLY") == "true" || (!number.is_empty() && labelled()?)).then_some("--allow-increase"))
}

/// 計測に使う本体を Chrome の Worker にも読み込み、3 OS の翻訳実行と参照実行を照合する。
fn browser(wasm: &str) -> Result<(), String> {
    let directory = "target/bench/browser";
    run(Command::new("node").args(["--test", "node/runtime/jit.test.mjs", "node/browser/files.test.mjs", "node/browser/run.test.mjs"]))?;
    run(Command::new("cargo").args(["run", "-q", "--locked", "-p", "sake-testkit", "--bin", "sake-guest", "--", directory, "--browser"]))?;
    run(Command::new("node").args(["node/browser/check.mjs", wasm, directory]))
}

/// Node のホストの時間・記憶・数。
pub fn node() -> Result<bool, String> {
    before()?;
    run(Command::new("cargo").args(["run", "-q", "--locked", "-p", "sake-testkit", "--bin", "sake-guest", "--", GUESTS]))?;
    built(&["-p", "sake-node", "--target", "wasm32-unknown-unknown"])?;
    let wasm = "target/wasm32-unknown-unknown/release/sake_node.wasm";
    let left = unfolded_maps(&std::fs::read(wasm).map_err(|error| format!("{wasm}: {error}"))?);
    if !left.is_empty() {
        return Err(format!("シェーダーを回す所に、展開されていない配列の map がある。要素を書き下すこと:\n{}", left.join("\n")));
    }
    let gate = Command::new("node").args(["node/bench.mjs", wasm, GUESTS, "--against", BEFORE]).args(allowed()?).status();
    let passed = gate.map_err(|error| format!("node: {error}"))?.success();
    if std::env::var_os("GITHUB_ACTIONS").is_some() || std::env::var_os("SAKE_CHROME").is_some() {
        browser(wasm)?;
    }
    Ok(passed)
}

/// 偽のホストで動かした試験のゲストの数 (crates/sake-bench)。
pub fn counts() -> Result<bool, String> {
    before()?;
    built(&["-p", "sake-bench"])?;
    let counts = std::path::absolute(COUNTS).map_err(|error| error.to_string())?;
    remove(&counts)?;
    let tool = std::path::absolute("target/release/sake-bench").map_err(|error| error.to_string())?;
    let kept = Command::new(Path::new(BEFORE).canonicalize().map_err(|error| error.to_string())?.join("target/release/sake-bench")).args(["--update", "--table"]).arg(&counts).current_dir(BEFORE).status();
    let mut gate = Command::new(tool);
    match kept.map_err(|error| format!("変更前の sake-bench: {error}"))?.code() {
        Some(0) => {
            gate.arg("--table").arg(&counts).args(allowed()?);
            if let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY") {
                gate.arg("--summary").arg(summary);
            }
        }
        // 変更前が性能の契約を破っていれば、照らせる数が無い。それを直す変更は、変更後が契約を全て守ることだけを求める。
        Some(1) => println!("変更前が性能の契約を破っているので、変更後は契約だけを確かめる"),
        code => return Err(format!("変更前の数を測れない ({code:?})")),
    }
    Ok(gate.status().map_err(|error| format!("sake-bench: {error}"))?.success())
}
