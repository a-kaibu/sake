//! 性能のゲート: 変更前 (main との分かれ目) と今の木を同じ機械で作って動かし、時間の比・記憶の予算・決まった入力から決まる数を比べる。

use std::path::Path;
use std::process::Command;

use sake_guestbuild::run;
use sake_guestbuild::tool::{at, output, remove};

use sake_ci::wasm::unfolded_calls;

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

/// 性能の増加を認めるのは、比較した範囲の全体が一つの squash merge である場合だけ。
/// 複数の変更のどれかのラベルで、別の変更の増加まで許してはいけない。
fn sole_commit(commits: &str) -> Option<&str> {
    let mut lines = commits.lines();
    let commit = lines.next()?;
    (lines.next().is_none() && commit.len() == 40 && commit.bytes().all(|byte| byte.is_ascii_hexdigit())).then_some(commit)
}

#[derive(serde::Deserialize)]
struct AssociatedPull {
    merge_commit_sha: Option<String>,
    merged_at: Option<String>,
    base: PullBase,
    labels: Vec<PullLabel>,
}

#[derive(serde::Deserialize)]
struct PullBase {
    r#ref: String,
}

#[derive(serde::Deserialize)]
struct PullLabel {
    name: String,
}

fn labelled_merge(commit: &str, pulls: &[AssociatedPull]) -> bool {
    // GitHub の一頁の上限まで来たら全てを調べたとは限らないので、許さない。
    if pulls.len() >= 100 {
        return false;
    }
    let mut exact = pulls.iter().filter(|pull| pull.merged_at.is_some() && pull.base.r#ref == "main" && pull.merge_commit_sha.as_deref() == Some(commit));
    let Some(pull) = exact.next() else { return false };
    exact.next().is_none() && pull.labels.iter().any(|label| label.name == "perf-increase")
}

/// 理由つきで認めた増加の置き場。
const WAIVERS: &str = "docs/perf-waivers";

/// 比べる範囲で足されたファイルだけが効く。前に足したものは、起点が進めば数に入っている。
fn waiver_files(added: &str) -> impl Iterator<Item = &str> {
    added.split_terminator('\0').filter(|path| Path::new(path).extension().is_some_and(|extension| extension == "tsv"))
}

/// `sake-bench` に渡す `--waivers` の引数。
fn waivers() -> Result<Vec<std::ffi::OsString>, String> {
    let base = git(&["-C", BEFORE, "rev-parse", "HEAD"])?;
    let added = output(Command::new("git").args(["diff", "--no-renames", "--name-only", "--diff-filter=A", "-z", &base, "HEAD", "--", WAIVERS]))?;
    let added = std::str::from_utf8(&added).map_err(|error| format!("{WAIVERS}: {error}"))?;
    let mut args = Vec::new();
    for path in waiver_files(added) {
        args.push("--waivers".into());
        args.push(std::path::absolute(path).map_err(|error| format!("{path}: {error}"))?.into_os_string());
    }
    Ok(args)
}

/// 増えた数を報告だけにする旗。比較範囲が一つの main への squash merge で、その PR が perf-increase を持つ場合だけ立てる。
fn allowed() -> Result<Option<&'static str>, String> {
    let repo = std::env::var("GITHUB_REPOSITORY").unwrap_or_default();
    if repo.is_empty() {
        return Ok(None);
    }
    let base = git(&["-C", BEFORE, "rev-parse", "HEAD"])?;
    let commits = git(&["rev-list", &format!("{base}..HEAD")])?;
    let Some(commit) = sole_commit(&commits) else { return Ok(None) };
    let body = output(Command::new("gh").args(["api", &format!("repos/{repo}/commits/{commit}/pulls?per_page=100")]))?;
    let pulls: Vec<AssociatedPull> = serde_json::from_slice(&body).map_err(|error| format!("比較範囲の PR: {error}"))?;
    Ok(labelled_merge(commit, &pulls).then_some("--allow-increase"))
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
    let left = unfolded_calls(&std::fs::read(wasm).map_err(|error| format!("{wasm}: {error}"))?);
    if !left.is_empty() {
        return Err(format!("画素を描く所に、展開されていない呼び出しがある。配列の map は要素を書き下し、テクセルを混ぜる関数は展開の指定 (#[inline]) を保つこと:\n{}", left.join("\n")));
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
            gate.arg("--table").arg(&counts).args(waivers()?).args(allowed()?);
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

#[cfg(test)]
mod waiver_tests {
    use super::*;

    const ONE: &str = "1111111111111111111111111111111111111111";
    const TWO: &str = "2222222222222222222222222222222222222222";

    fn pull(commit: &str, branch: &str, merged: bool, labelled: bool) -> AssociatedPull {
        AssociatedPull {
            merge_commit_sha: Some(commit.to_owned()),
            merged_at: merged.then(|| "2026-12-30T00:00:00Z".to_owned()),
            base: PullBase { r#ref: branch.to_owned() },
            labels: labelled.then(|| PullLabel { name: "perf-increase".to_owned() }).into_iter().collect(),
        }
    }

    #[test]
    fn more_than_one_commit_never_waives_the_range() {
        assert_eq!(sole_commit(ONE), Some(ONE));
        assert_eq!(sole_commit(&format!("{ONE}\n{TWO}")), None);
        assert_eq!(sole_commit(""), None);
        assert_eq!(sole_commit("not-a-commit"), None);
    }

    #[test]
    fn only_the_one_exact_labelled_main_merge_waives_an_increase() {
        assert!(labelled_merge(ONE, &[pull(ONE, "main", true, true)]));
        assert!(!labelled_merge(ONE, &[pull(ONE, "main", true, false), pull(TWO, "main", true, true)]));
        assert!(!labelled_merge(ONE, &[pull(ONE, "main", false, true)]));
        assert!(!labelled_merge(ONE, &[pull(ONE, "other", true, true)]));
        assert!(!labelled_merge(ONE, &[pull(ONE, "main", true, true), pull(ONE, "main", true, true)]));
        assert!(!labelled_merge(ONE, &[]));
        let truncated: Vec<_> = std::iter::once(pull(ONE, "main", true, true)).chain((0..99).map(|_| pull(TWO, "main", true, true))).collect();
        assert!(!labelled_merge(ONE, &truncated));
    }

    #[test]
    fn only_table_files_added_in_the_range_waive() {
        let added = "docs/perf-waivers/3168.tsv\0docs/perf-waivers/README.md\0";
        assert_eq!(waiver_files(added).collect::<Vec<_>>(), ["docs/perf-waivers/3168.tsv"]);
        assert_eq!(waiver_files("").count(), 0);
    }

    #[test]
    fn github_response_identifies_the_merge_not_a_related_pr() {
        let response = format!(r#"[{{"merge_commit_sha":"{ONE}","merged_at":"2026-12-30T00:00:00Z","base":{{"ref":"main"}},"labels":[{{"name":"perf-increase"}}]}}]"#);
        let pulls: Vec<AssociatedPull> = serde_json::from_str(&response).unwrap();
        assert!(labelled_merge(ONE, &pulls));
        assert!(!labelled_merge(TWO, &pulls));
    }
}
