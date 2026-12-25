//! 実ゲームの体験版の継続ベンチが、外 (VN Mirror Archive) を読まず GitHub Packages の固定した層だけで動くことを保つ。
//!
//! - docs/trials.tsv の行は 10 欄 (sha256 codepage steps engine year exe layer cross screen about) で、layer は
//!   `sha256:<64 桁の 16 進>` (置き場に置いた層のダイジェスト。CI は中身をこれで照らす)。
//! - 行ごとに継続ベンチの基準 docs/trial-bench/<sha>.tsv がある。基準だけ残った体験版も無い。
//! - CI が動かす scripts/ci/trials.sh は外から取らない (`prof fetch` も目録の URL も書かない)。取るのは
//!   scripts/ci/trial_store.py の `pull` だけ。
//! - 置き場へ置く scripts/ci/trials-store.sh は sake の出力を `| head` で途中で閉じない (書く側が失敗し、
//!   pipefail で仕事が落ちる。PR #108 の最初の trials-store)。
//! - trials.sh は体験版のディレクトリ (`$dir`) の中へ書かない (ゲストがファイルの一覧で見て実行が変わり、手元と
//!   CI で数が違った。PR #108 の .layer)。
//! - 継続ベンチは取った体験版のまっさらな写しで動かす (`fresh`。ゲームは自分のディレクトリへセーブなどを書くので、
//!   前の実行の書いたものが残ると数が変わる)。
//! - 継続ベンチは仮想の時計で動かす (`--virtual-clock`。実時間に頼ると数が揺れて基準と照らせない)。
//!
//! 意味は scripts/ci/test_trial_store.py (層の固め方・ダイジェストの照らし方) と
//! scripts/ci/test_trial_bench.py (基準との照らし方)、試験
//! `sake_host_native::the_virtual_clock_moves_only_with_steps_and_sleeps` が確かめる。

use crate::{Repo, Report, Rule};

/// 体験版の一覧。
const LIST: &str = "docs/trials.tsv";
/// 継続ベンチの基準の置き場。
const BENCH: &str = "docs/trial-bench/";
/// 基準に書かない、API の一覧だけで決まる数。
const API_ONLY: &str = "missing.count\t";
/// CI が動かす台本。
const SCRIPT: &str = "scripts/ci/trials.sh";
/// 置き場から取る手順。
const PULL: &str = "scripts/ci/trial_store.py pull";
/// 継続ベンチをまっさらな写しで動かす行。
const FRESH: &str = "path=\"$(fresh \"$sha\" bench \"$exe\")\"";
/// 体験版のディレクトリの中へ書く印。
const INTO_GAME: &str = "> \"$dir/";
/// 置き場へ置く台本。
const STORE: &str = "scripts/ci/trials-store.sh";
/// 出力を途中で閉じる管 (書く側が失敗して止まる)。
const CUT: &str = "| head";
/// 仮想の時計。
const CLOCK: &str = "--virtual-clock";
/// 外から取る手掛かり。
const OUTSIDE: [&str; 3] = ["prof fetch", "a-kaibu.github.io/mirror", "huggingface.co"];
/// 欄の数。
const FIELDS: usize = 10;

/// 層のダイジェストか (`sha256:` と 64 桁の小文字の 16 進)。
fn pinned(layer: &str) -> bool {
    layer.strip_prefix("sha256:").is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

/// 継続ベンチが固定した層だけで動く。
pub fn trials_store(repo: &Repo, report: &mut Report) {
    let mut listed = Vec::new();
    for (line_no, line) in (1..).zip(repo.text(LIST).lines()) {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let [sha, _, _, _, _, _, layer, _, _, _] = fields.as_slice() else {
            report.add(LIST, line_no, format!("欄が {} ある ({FIELDS} 欄: sha256 codepage steps engine year exe layer cross screen about)", fields.len()));
            continue;
        };
        if !pinned(layer) {
            report.add(LIST, line_no, format!("{sha} の層が固定されていない ({layer})。trials-store が出したダイジェストを書く"));
        }
        if !repo.has(&format!("{BENCH}{sha}.tsv")) {
            report.add(LIST, line_no, format!("{sha} の継続ベンチの基準 {BENCH}{sha}.tsv が無い (TRIAL_BENCH_UPDATE=1 scripts/ci/trials.sh で作る)"));
        }
        listed.push(*sha);
    }
    for (path, text) in repo.under(BENCH, ".tsv") {
        if let Some(at) = text.lines().position(|line| line.starts_with(API_ONLY)) {
            report.add(path, at.saturating_add(1), "まだ無い関数の数は動きによらず API の一覧だけで決まる。基準に書くと、関数を足す全ての PR が衝突する (この行を消す)");
        }
        let sha = path.trim_start_matches(BENCH).trim_end_matches(".tsv");
        if !listed.contains(&sha) {
            report.add(path, 1, format!("{sha} は {LIST} に無い (基準だけ残っている)"));
        }
    }
    let script = repo.text(SCRIPT);
    for (line_no, line) in (1..).zip(script.lines()) {
        if line.trim_start().starts_with('#') {
            continue;
        }
        if line.contains(INTO_GAME) {
            report.add(SCRIPT, line_no, "体験版のディレクトリの中へ書いている (ゲストが見て実行が変わる)。ディレクトリの外に置く");
        }
        if let Some(needle) = OUTSIDE.iter().find(|needle| line.contains(*needle)) {
            report.add(SCRIPT, line_no, format!("CI が外から体験版を取っている ({needle})。置き場の層を {PULL} で取る"));
        }
    }
    for (line_no, line) in (1..).zip(repo.text(STORE).lines()) {
        if !line.trim_start().starts_with('#') && line.contains(CUT) {
            report.add(STORE, line_no, "出力を | head で途中で閉じている (書く側が失敗する)。全て読んでから 1 行目を取る");
        }
    }
    for (needle, why) in [(PULL, "置き場の層を取っていない"), (CLOCK, "継続ベンチを仮想の時計で動かしていない (数が揺れる)"), (FRESH, "継続ベンチをまっさらな写しで動かしていない (前の実行が書いたものが残る)")] {
        if !script.contains(needle) {
            report.add(SCRIPT, 1, why);
        }
    }
}

/// 最初の体験版の行の欄を書き換える。
fn first_row(repo: &mut Repo, change: impl Fn(&mut Vec<String>)) {
    repo.edit(LIST, |text| {
        let mut done = false;
        let mut out = String::new();
        for line in text.lines() {
            if !done && !line.starts_with('#') && !line.trim().is_empty() {
                let mut fields: Vec<String> = line.split('\t').map(str::to_owned).collect();
                change(&mut fields);
                out.push_str(&fields.join("\t"));
                done = true;
            } else {
                out.push_str(line);
            }
            out.push('\n');
        }
        out
    });
}

/// 自己試験: まだ無い関数の数を基準に戻す。
fn absent_count(repo: &mut Repo) {
    repo.append("docs/trial-bench/0b719b12ff7d.tsv", "missing.count\t71\n");
}

/// 自己試験: 層を固定しない。
pub(crate) fn unpinned(repo: &mut Repo) {
    first_row(repo, |fields| {
        if let Some(layer) = fields.get_mut(6) {
            "-".clone_into(layer);
        }
    });
}

/// 自己試験: 欄を一つ落とす。
pub(crate) fn short_row(repo: &mut Repo) {
    first_row(repo, |fields| {
        if fields.len() > 6 {
            fields.remove(6);
        }
    });
}

/// 自己試験: 最初の体験版の基準を消す。
pub(crate) fn no_baseline(repo: &mut Repo) {
    let sha = repo.text(LIST).lines().find(|line| !line.starts_with('#') && !line.trim().is_empty()).and_then(|line| line.split('\t').next()).map(str::to_owned);
    if let Some(sha) = sha {
        repo.remove(&format!("{BENCH}{sha}.tsv"));
    }
}

/// 自己試験: 一覧に無い体験版の基準を残す。
pub(crate) fn stale_baseline(repo: &mut Repo) {
    repo.edit(&format!("{BENCH}000000000000.tsv"), |_| "key\tvalue\n".to_owned());
}

/// 自己試験: CI で目録から取る。
pub(crate) fn fetches(repo: &mut Repo) {
    repo.edit(SCRIPT, |text| text.replacen(PULL, "target/release/sake prof fetch", 1));
}

/// 自己試験: 実時間で動かす。
pub(crate) fn real_clock(repo: &mut Repo) {
    repo.edit(SCRIPT, |text| text.replace(CLOCK, ""));
}

/// 自己試験: 取った体験版をそのまま動かす。
pub(crate) fn in_place(repo: &mut Repo) {
    repo.edit(SCRIPT, |text| text.replacen(FRESH, "path=\"$games/$sha/$exe\"", 1));
}

/// 自己試験: 取ったダイジェストの印を体験版のディレクトリの中に書く。
pub(crate) fn marker_inside(repo: &mut Repo) {
    repo.edit(SCRIPT, |text| text.replacen("> \"$dir.layer\"", "> \"$dir/.layer\"", 1));
}

/// 自己試験: 置き場へ置く台本で出力を途中で閉じる。
pub(crate) fn cut_pipe(repo: &mut Repo) {
    repo.edit(STORE, |text| text.replacen("--cache \"$cache\")\"", "--cache \"$cache\" | head -n 1)\"", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "trials-store",
    kind: crate::Kind::Ledger,
    about: "docs/trials.tsv の体験版は GitHub Packages に置いた層のダイジェストで固定し、行ごとに docs/trial-bench/<sha>.tsv の基準があり (API の一覧だけで決まる数は書かない)、CI の trials.sh は外から取らず、継続ベンチを仮想の時計で動かす",
    check: trials_store,
    breaks: &[absent_count, unpinned, short_row, no_baseline, stale_baseline, fetches, real_clock, cut_pipe, marker_inside, in_place],
};
