//! 実ゲームの体験版で、参照実行器と翻訳した実行 (baseline と最適化) を比べる CI の手順を保つ。
//!
//! - .github/workflows/ci.yml の trials の仕事が scripts/ci/trials.sh を動かす。
//! - trials.sh は参照実行器で記録し (`--engine reference --record`)、baseline と最適化の段の両方で
//!   `replay --cross` する (どちらかを落とすと、その段の誤りが実ゲームで見えなくなる)。
//! - trials.sh は比べる行を `trial_bench.py cross docs/trials.tsv` から取る (全ての体験版を比べる)。
//! - docs/trials.tsv に体験版が一つ以上あり、どの行の cross (比べる頭の命令数) も 1 以上 steps 以下 (比べずに
//!   済ませる体験版を置けない)。
//! - 継続ベンチと参照実行器の記録は、どちらも docs/trial-input/<sha>.txt の入力を届ける (片方だけだと、比べる実行と
//!   測る実行が違う)。台本はどれも docs/trials.tsv の体験版のもの (どの実行にも届かない台本を置けない)。
//! - trace::cross_replay は形を `Executors::Other` で確かめてから再生する (別の実行器で、他の形は全て同じ)。
//!
//! 意味は試験 `sake::trace a_record_replays_on_the_other_executors` が確かめる。

use crate::{Repo, Report, Rule};

/// CI。
const CI: &str = ".github/workflows/ci.yml";
/// 体験版の台本。
const SCRIPT: &str = "scripts/ci/trials.sh";
/// 体験版の一覧。
const LIST: &str = "docs/trials.tsv";
/// 記録と再生。
const TRACE: &str = "crates/sake/src/trace/mod.rs";
/// CI の手順 (題名の画面を照らす段も同じ台本を動かすので、比べる長さを渡す段の行で見る)。
const STEP: &str = "|| 1 }}\n        run: scripts/ci/trials.sh";
/// 比べる頭の長さ。PR と main の push だけが短い頭で、他の run (毎朝) は cross 欄の全て。
const SHARE: &str = "          TRIALS_CROSS_SHARE: ${{ (github.event_name == 'pull_request' || github.event_name == 'push') && 4 || 1 }}\n";
/// 比べる段。
const ENGINES: &str = "for engine in baseline optimizing; do";
/// 参照実行器で記録する選択肢。
const RECORD: &str = "--engine reference --codepage \"$codepage\" --screen \"$screen\" --steps \"$cross\" --virtual-clock --no-guest \"${input[@]}\" --record \"$record\"";
/// 継続ベンチも同じ入力の台本を届ける。
const BENCH: &str = "--steps \"$steps\" --virtual-clock \"${input[@]}\"";
/// 入力の台本の置き場。
const INPUTS: &str = "docs/trial-input/";
/// 比べる行を一覧の全ての行から取る。
const ROWS: &str = "rows=\"$(python3 -B scripts/ci/trial_bench.py cross docs/trials.tsv";
/// 別の実行器での再生。
const CROSS: &str = "--engine \"$engine\" --no-guest --cross";
/// cross_replay の形の確かめ。
const SHAPE: &str = "shape(trace, executor, program, options, Executors::Other)?;";

/// 体験版で実行器どうしを比べる手順が揃っている。
pub fn trials_cross(repo: &Repo, report: &mut Report) {
    if !repo.text(CI).contains(STEP) {
        report.add(CI, 1, "CI が scripts/ci/trials.sh (体験版で実行器どうしを比べる) を動かしていない");
    }
    if !repo.text(CI).contains(SHARE) {
        report.add(CI, 1, "毎朝の run が cross 欄の命令数の全てを比べない (短い頭で済ませるのは PR と main の push だけ)");
    }
    let script = repo.text(SCRIPT);
    for (needle, why) in [(ENGINES, "baseline と最適化の段の両方を比べていない"), (RECORD, "参照実行器で、入力の台本を届けて記録していない"), (BENCH, "継続ベンチが入力の台本 (docs/trial-input) を届けていない"), (CROSS, "replay --cross で別の実行器として再生していない"), (ROWS, "比べる行を docs/trials.tsv の全ての行から取っていない")] {
        if !script.contains(needle) {
            report.add(SCRIPT, 1, why);
        }
    }
    let list = repo.text(LIST);
    let rows: Vec<(usize, &str)> = (1..).zip(list.lines()).filter(|(_, line)| !line.starts_with('#') && !line.trim().is_empty()).collect();
    if rows.is_empty() {
        report.add(LIST, 1, "比べる体験版が無い");
    }
    for (index, line) in rows {
        if !crossed(line) {
            report.add(LIST, index, "cross (参照実行器と比べる頭の命令数) が 1 以上 steps 以下の数でない");
        }
    }
    for (script, _) in repo.under(INPUTS, "") {
        let sha = script.trim_start_matches(INPUTS).strip_suffix(".txt");
        if !sha.is_some_and(|sha| list.lines().any(|line| line.split('\t').next() == Some(sha))) {
            report.add(script, 1, "docs/trials.tsv の体験版の <sha>.txt でない入力の台本 (どの実行にも届かない)");
        }
    }
    let cross = repo.text(TRACE).split("pub fn cross_replay<").nth(1).and_then(|rest| rest.split("\n}\n").next()).unwrap_or("");
    if !cross.contains(SHAPE) {
        report.add(TRACE, 1, "cross_replay が形を Executors::Other で確かめていない");
    }
}

/// 行の cross 欄 (8 つ目) が 1 以上 steps 欄 (3 つ目) 以下の命令数。
fn crossed(line: &str) -> bool {
    let fields: Vec<&str> = line.split('\t').collect();
    let count = |index: usize| fields.get(index).filter(|text| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())).and_then(|text| text.parse::<u64>().ok());
    matches!((count(2), count(7)), (Some(steps), Some(cross)) if (1..=steps).contains(&cross))
}

/// 自己試験: 最初の体験版を比べない (cross を no にする)。
pub(crate) fn not_crossed(repo: &mut Repo) {
    repo.edit(LIST, |text| {
        let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
        if let Some(line) = lines.iter_mut().find(|line| !line.starts_with('#') && !line.trim().is_empty()) {
            let mut fields: Vec<&str> = line.split('\t').collect();
            if let Some(cross) = fields.get_mut(7) {
                *cross = "no";
            }
            *line = fields.join("\t");
        }
        lines.join("\n") + "\n"
    });
}

/// 自己試験: 比べる行を一覧から取らない (台本に書いた一本だけを比べる)。
pub(crate) fn own_rows(repo: &mut Repo) {
    repo.edit(SCRIPT, |text| text.replacen(ROWS, "rows=\"$(printf 'one\\t932\\t1\\t1024x768\\tgame.exe' #", 1));
}

/// 自己試験: 最適化の段だけを比べる。
pub(crate) fn one_engine(repo: &mut Repo) {
    repo.edit(SCRIPT, |text| text.replacen(ENGINES, "for engine in optimizing; do", 1));
}

/// 自己試験: 継続ベンチが入力の台本を届けない。
pub(crate) fn bench_without_input(repo: &mut Repo) {
    repo.edit(SCRIPT, |text| text.replacen(BENCH, "--steps \"$steps\" --virtual-clock", 1));
}

/// 自己試験: 一覧に無い体験版の入力の台本を置く。
pub(crate) fn stray_input(repo: &mut Repo) {
    repo.append("docs/trial-input/000000000000.txt", "input 0 move 0 0");
}

/// 自己試験: CI から外す。
pub(crate) fn not_run(repo: &mut Repo) {
    repo.edit(CI, |text| text.replacen(STEP, "|| 1 }}\n        run: true", 1));
}

/// 自己試験: 毎朝の run も短い頭だけを比べる。
pub(crate) fn always_short(repo: &mut Repo) {
    repo.edit(CI, |text| text.replacen("&& 4 || 1 }}", "&& 4 || 4 }}", 1));
}

/// 自己試験: 体験版を全て外す。
pub(crate) fn empty_list(repo: &mut Repo) {
    repo.edit(LIST, |text| text.lines().filter(|line| line.starts_with('#')).flat_map(|line| [line, "
"]).collect());
}

/// 自己試験: 形を確かめずに再生する。
pub(crate) fn unchecked(repo: &mut Repo) {
    repo.edit(TRACE, |text| text.replacen(SHAPE, "", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "trials-cross",
    kind: crate::Kind::Structure,
    about: "CI は docs/trials.tsv の全ての体験版を cross 欄の命令数まで (PR と main の push はその 4 分の 1 まで) 参照実行器で記録し、baseline と最適化の段で replay --cross して結果が同じことを確かめる (cross_replay は実行器の他の形を全て比べる)",
    check: trials_cross,
    breaks: &[always_short, bench_without_input, stray_input, one_engine, not_run, empty_list, unchecked, not_crossed, own_rows],
};
