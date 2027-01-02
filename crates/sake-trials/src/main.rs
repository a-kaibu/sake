//! 実ゲームの体験版 (docs/trials.tsv) で sake を確かめる道具。リポジトリの頂で動かす。
//!
//! 体験版は外 (VN Mirror Archive) から取らず、固定したものを置き場 (GitHub Packages) から docs/trials.tsv の層のダイジェストで取って
//! target/trials へ展開する。ゲームは自分のディレクトリへ書くので、取ったものはそのまま残し、毎回まっさらな写し (target/trials-run) で動かす。

mod record;
mod runs;
mod store;

use std::path::Path;
use std::process::ExitCode;

use sake_guestbuild::tool::read;
use sake_trials::bench::Numbers;
use sake_trials::table::{self, Trial};

const TRIALS: &str = "docs/trials.tsv";
/// 体験版ごとの基準 (`<sha>.tsv`)。
const BENCH: &str = "docs/trial-bench";
/// 体験版ごとの場面 (`<sha>/plan.txt`・`windows.txt` か `excluded.txt`)。
const SCENES: &str = "docs/trial-scenes";

const USAGE: &str = "使い方: sake-trials <命令> [<体験版>...]
体験版は docs/trials.tsv の sha か、ALL (全て) か、SAMPLE (一番軽い二つ)。

  bench [--update] <体験版>...   仮想の時計で動かした数を docs/trial-bench と照らす (--update なら書き直す)。target/wasm32-unknown-unknown/release/sake_node.wasm を Node で動かし、target/release/sake で記録を読む
  cross [--head N] <体験版>...   参照実行器で頭の cross 欄 (--head があればその N 分の 1) の命令までを記録し、baseline と最適化の段で
                                 再生して、ホストとのやり取り・画面と音・終わり方が全て同じことを確かめる
  stages [--update] <体験版>...  題名の画面に着くかを docs/trial-stages.tsv と照らす。target/wasm32-unknown-unknown/release/sake_node.wasm を使う
  stale                          Windows の記録を撮り直す体験版を、五つまでの組にして JSON で出す
  machine                        この Windows を記録のために設定する (使い捨ての CI の機械だけで使う)
  record <体験版>...             この Windows で台本を動かし、画面の記録を target/trials-windows に書く (マウスとキーボードを奪う)
  store                          置き場に無い体験版を VN Mirror Archive から取って置く";

/// 一覧の全ての体験版。
fn trials() -> Result<Vec<Trial>, String> {
    table::trials(&read(Path::new(TRIALS))?)
}

/// 体験版の基準 (無ければ空)。
fn baseline(sha: &str) -> Result<Numbers, String> {
    let path = Path::new(BENCH).join(format!("{sha}.tsv"));
    if path.is_file() { Ok(Numbers::of_table(&read(&path)?)) } else { Ok(Numbers::default()) }
}

/// `names` の選ぶ体験版を、長くかかるものから。
fn chosen<'a>(trials: &'a [Trial], names: &[&str]) -> Result<Vec<&'a Trial>, String> {
    let costs = trials.iter().map(|trial| Ok((trial.sha.as_str(), baseline(&trial.sha)?.cost()))).collect::<Result<std::collections::BTreeMap<_, _>, String>>()?;
    table::chosen(trials, names, |trial| costs.get(trial.sha.as_str()).copied().unwrap_or(0))
}

/// 命令を行う。確かめたことが成り立てば真。
fn answer(args: &[&str]) -> Result<bool, String> {
    let trials = trials()?;
    match args {
        ["bench", "--update", names @ ..] => runs::bench(&chosen(&trials, names)?, true),
        ["bench", names @ ..] => runs::bench(&chosen(&trials, names)?, false),
        ["cross", "--head", part, names @ ..] => runs::cross(&chosen(&trials, names)?, part.parse().map_err(|_| format!("--head が 1 以上の数でない: {part}"))?),
        ["cross", names @ ..] => runs::cross(&chosen(&trials, names)?, std::num::NonZeroU64::MIN),
        ["stages", "--update", names @ ..] => runs::stages(&trials, &chosen(&trials, names)?, true),
        ["stages", names @ ..] => runs::stages(&trials, &chosen(&trials, names)?, false),
        ["stale"] => record::stale(&trials),
        ["machine"] => record::machine(),
        ["record", names @ ..] => record::record(&chosen(&trials, names)?),
        ["store"] => runs::store(&trials),
        _ => Err(USAGE.to_owned()),
    }
}

fn main() -> ExitCode {
    sake_guestbuild::tool::main("sake-trials", answer)
}
