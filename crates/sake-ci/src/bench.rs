//! 性能のゲート: 変更前 (main との分かれ目) と今の木を同じ機械で作って動かし、時間の比・記憶の予算・決まった入力から決まる数を比べる。

use std::path::Path;
use std::process::Command;

use sake_guestbuild::run;
use sake_guestbuild::tool::{at, output, remove};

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

/// 変更前を別の作業木に出す。main の毎時の run では前に確かめたコミット (`BASE`)、それが無ければ main との分かれ目。main の上では一つ前。
fn before() -> Result<(), String> {
    let base = match std::env::var("BASE") {
        Ok(base) if !base.is_empty() => base,
        _ => git(&["merge-base", "HEAD", "origin/main"])?,
    };
    let base = if base == git(&["rev-parse", "HEAD"])? { "HEAD^".to_owned() } else { base };
    remove(Path::new(BEFORE))?;
    git(&["worktree", "prune"])?;
    git(&["worktree", "add", "--quiet", "--detach", BEFORE, &base]).map(drop)
}

/// 変更前と今を、同じ作り方で作る (作り方が違うと、前後の比較が設定の差を測る)。順に作る: 機械語を作る段は一つでも CPU を使い切り、二つを並べると CI で
/// 592 秒が 780 秒になった。
fn built(args: &[&str], trees: &[&str]) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|error| error.to_string())?;
    trees.iter().try_for_each(|tree| run(Command::new("cargo").arg("build").args(args).args(["--release", "--locked"]).current_dir(tree).env("CARGO_TARGET_DIR", "target").env("RUSTC_WRAPPER", &me)))
}

/// scope の起点と計測の起点は違いうる。実際に比べる二つの木で、wasm の入力が等しいことを確かめる。
fn same_wasm() -> Result<bool, String> {
    if std::env::var("GITHUB_ACTIONS").as_deref() != Ok("true") || !git(&["status", "--porcelain", "--untracked-files=normal"])?.is_empty() {
        return Ok(false);
    }
    let base = git(&["-C", BEFORE, "rev-parse", "HEAD"])?;
    let paths = output(Command::new("git").args(["diff", "--no-renames", "--name-only", "-z", &base, "HEAD", "--"]))?;
    Ok(std::str::from_utf8(&paths).is_ok_and(|paths| paths.split_terminator('\0').all(sake_ci::jobs::external_to_binaries)))
}

/// JavaScript だけを変えたら二つのホストに同じ wasm を渡す。前後のホストの読み込み・交互の計測はそのまま。
fn built_node(wasm: &str) -> Result<(), String> {
    let args = ["-p", "sake-node", "--target", "wasm32-unknown-unknown"];
    if !same_wasm()? {
        return built(&args, &[BEFORE, "."]);
    }
    println!("wasm の入力が同じなので、前後のホストに同じものを渡す");
    built(&args, &["."])?;
    let to = Path::new(BEFORE).join(wasm);
    let parent = to.parent().ok_or("変更前の wasm の置き場が無い")?;
    std::fs::create_dir_all(parent).map_err(at(parent))?;
    std::fs::copy(wasm, &to).map_err(at(&to))?;
    Ok(())
}

/// 増えた数を報告だけにする旗。比べる範囲に、増えるのを認めるラベル perf-increase を付けた PR が入っていれば立てる (ジョブを再実行すれば
/// 読み直す)。
fn allowed() -> Result<Option<&'static str>, String> {
    let repo = std::env::var("GITHUB_REPOSITORY").unwrap_or_default();
    if repo.is_empty() {
        return Ok(None);
    }
    let base = git(&["-C", BEFORE, "rev-parse", "HEAD"])?;
    for commit in git(&["rev-list", &format!("{base}..HEAD")])?.lines() {
        let names = output(Command::new("gh").args(["api", &format!("repos/{repo}/commits/{commit}/pulls"), "--jq", ".[].labels[].name"]))?;
        if names.split(|byte| *byte == b'\n').any(|name| name == b"perf-increase") {
            return Ok(Some("--allow-increase"));
        }
    }
    Ok(None)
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
    let wasm = "target/wasm32-unknown-unknown/release/sake_node.wasm";
    built_node(wasm)?;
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
    built(&["-p", "sake-bench"], &[BEFORE, "."])?;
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
