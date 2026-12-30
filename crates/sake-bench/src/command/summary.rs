//! 本数の表の書き方。

use super::*;

/// シナリオ `names` のそれぞれを Cachegrind の下で動かした、ホストの CPU の命令の数。CPU の数だけ同時に動かす
/// (一つずつ動かすと bench のジョブの大半がこの待ちになる)。一つだけを数える関数は置かない。
///
/// # 契約
/// - 拒む: valgrind を動かせない、失敗した、数を読めなければ、その理由 (最初に見つかったもの)
/// - 後: `names` と同じ順の、自分を `--run-one <名前>` で Cachegrind の下で動かした命令の数 (Ir) @test(counts_follow_the_order_of_names)
/// - 失敗: 変えうる 外のファイル — 一時のディレクトリは消す
pub(super) fn instructions(names: &[&str]) -> Result<Vec<u64>, String> {
    instructions_with(names, |me, out, name| {
        Command::new("valgrind")
            .args(["--tool=cachegrind", "--cache-sim=no", "--branch-sim=no", "--quiet"])
            .arg(format!("--cachegrind-out-file={}", out.display()))
            .arg(me)
            .args(["--run-one", name])
            .status()
            .map_err(|error| format!("valgrind を動かせない ({error})。--no-instructions で命令の数を数えずに測れる"))
    })
}

/// [`instructions`] の本体。`run` が自分 `me` のシナリオ `name` を、出力ファイル `out` へ数えて動かす。
///
/// # 契約
/// - 拒む: `run` の拒む理由、失敗した終了、数を読めなければ、その理由 (最初に見つかったもの)
/// - 後: `names` と同じ順の、`out` の summary の数 @test(counts_follow_the_order_of_names)
/// - 失敗: 変えうる 外のファイル — 一時のディレクトリは消す
pub(super) fn instructions_with(names: &[&str], run: impl Fn(&Path, &Path, &str) -> Result<std::process::ExitStatus, String> + Sync) -> Result<Vec<u64>, String> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let me = std::env::current_exe().map_err(|error| format!("自分の実行ファイル: {error}"))?;
    let scratch = Scratch::new("bench").map_err(|error| format!("一時ディレクトリ: {error}"))?;
    let next = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get).min(names.len().max(1));
    let one = |name: &str| -> Result<u64, String> {
        let out = scratch.join(format!("{name}.cachegrind"));
        let status = run(&me, &out, name)?;
        if !status.success() {
            return Err(format!("{name}: Cachegrind の下の実行が失敗した ({status})"));
        }
        summary(&out)
    };
    let mut counts: Vec<Option<Result<u64, String>>> = names.iter().map(|_| None).collect();
    std::thread::scope(|scope| {
        let pulled: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut got = Vec::new();
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(name) = names.get(at) else { break };
                        got.push((at, one(name)));
                    }
                    got
                })
            })
            .collect();
        for worker in pulled {
            for (at, count) in worker.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)) {
                if let Some(slot) = counts.get_mut(at) {
                    *slot = Some(count);
                }
            }
        }
    });
    counts.into_iter().zip(names).map(|(count, name)| count.unwrap_or_else(|| Err(format!("{name}: 数えられなかった")))).collect()
}

/// Cachegrind の出力ファイルの `summary:` の行の数。
pub(super) fn summary(path: &Path) -> Result<u64, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let line = text.lines().find_map(|line| line.strip_prefix("summary:")).ok_or(format!("{}: summary の行が無い", path.display()))?;
    let first = line.split_whitespace().next().unwrap_or_default();
    first.parse::<u64>().map_err(|error| format!("{}: summary {first}: {error}", path.display()))
}
