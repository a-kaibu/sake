//! インストーラーで入れる体験版を、入れた後の置き方で動かすことを保つ。
//!
//! 書庫のまま起動すると、展開しただけのしるしを見て一枚の画面で終わる体験版がある (47d84c6ec2da)。止まらずに終わる
//! ので、数だけでは置き方の誤りと分からない。
//!
//! - docs/trial-installs.tsv の行は 2 欄 (sha256 file) で、体験版は docs/trials.tsv にあり、その実行ファイル (exe 欄) も
//!   残すファイルに入っている。
//! - scripts/ci/trials.sh の写しを作る手順 (`fresh`) が台帳を当て、当てられなければ止まる。
//!
//! 意味 (書いたファイルだけが残る) は scripts/ci/test_trial_install.py が確かめ、trials.sh が毎回それを走らせる。

use crate::{Repo, Report, Rule};

/// 入れた後の置き方の台帳。
const INSTALLS: &str = "docs/trial-installs.tsv";
/// 体験版の一覧。
const LIST: &str = "docs/trials.tsv";
/// CI が動かす台本。
const SCRIPT: &str = "scripts/ci/trials.sh";
/// 写しに台帳を当てる行 (`fresh` の中)。
const APPLY: &str = "python3 -B scripts/ci/trial_install.py docs/trial-installs.tsv \"$sha\" \"$work\" || return 1";
/// 台帳を当てる手順の試験。
const TESTED: &str = "python3 -B scripts/ci/test_trial_install.py";
/// 写しを作る手順の始まりと終わり。
const FRESH: (&str, &str) = ("\nfresh() {\n", "\n}\n");

/// 写しを作る手順の本体。
fn fresh_body(script: &str) -> &str {
    let (start, end) = FRESH;
    script.split_once(start).and_then(|(_, rest)| rest.split_once(end)).map_or("", |(body, _)| body)
}

/// 入れた後の置き方で動かす。
pub fn trial_installs(repo: &Repo, report: &mut Report) {
    let trials: Vec<(&str, &str)> = repo
        .text(LIST)
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut fields = line.split('\t');
            Some((fields.next()?, fields.nth(4)?))
        })
        .collect();
    let mut rows = Vec::new();
    for (line_no, line) in (1..).zip(repo.text(INSTALLS).lines()) {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let Some((sha, file)) = line.split_once('\t').filter(|(_, file)| !file.contains('\t')) else {
            report.add(INSTALLS, line_no, "欄が 2 つでない (sha256 file)");
            continue;
        };
        rows.push((line_no, sha, file));
    }
    for (index, (line_no, sha, _)) in rows.iter().enumerate() {
        if rows.iter().take(index).any(|(_, seen, _)| seen == sha) {
            continue;
        }
        match trials.iter().find(|(listed, _)| listed == sha) {
            None => report.add(INSTALLS, *line_no, format!("{sha} は {LIST} に無い")),
            Some((_, exe)) if !rows.iter().any(|(_, row, file)| row == sha && file == exe) => {
                report.add(INSTALLS, *line_no, format!("{sha} の実行ファイル {exe} が残すファイルに無い"));
            }
            Some(_) => {}
        }
    }
    let script = repo.text(SCRIPT);
    if !fresh_body(script).lines().any(|line| line.trim() == APPLY) {
        report.add(SCRIPT, 1, format!("写しを作る手順 fresh が入れた後の置き方 ({INSTALLS}) を当てていない"));
    }
    if !script.lines().any(|line| line.trim() == TESTED) {
        report.add(SCRIPT, 1, "入れた後の置き方を当てる手順の試験を走らせていない");
    }
}

/// 自己試験: 写しに台帳を当てない。
fn as_extracted(repo: &mut Repo) {
    repo.edit(SCRIPT, |text| text.replacen(APPLY, "", 1));
}

/// 自己試験: 当てられなくても続ける。
fn ignored_failure(repo: &mut Repo) {
    repo.edit(SCRIPT, |text| text.replacen(APPLY, &APPLY.replace("return 1", "true"), 1));
}

/// 自己試験: 手順の試験を走らせない。
fn untested(repo: &mut Repo) {
    repo.edit(SCRIPT, |text| text.replacen(TESTED, "", 1));
}

/// 自己試験: 一覧に無い体験版の置き方を書く。
fn unlisted_trial(repo: &mut Repo) {
    repo.edit(INSTALLS, |text| format!("{text}000000000000\tgame.exe\n"));
}

/// 自己試験: 実行ファイルを残さない。
fn no_exe(repo: &mut Repo) {
    repo.edit(INSTALLS, |text| text.replace(".exe\n", ".old\n"));
}

/// 自己試験: 欄を足す。
fn wide_row(repo: &mut Repo) {
    repo.edit(INSTALLS, |text| format!("{text}000000000000\tgame.exe\tmore\n"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "trial-installs",
    kind: crate::Kind::Ledger,
    about: "インストーラーで入れる体験版は docs/trial-installs.tsv のファイルだけを残した写しで動かす。台帳の体験版は docs/trials.tsv にあり、実行ファイルを残す",
    check: trial_installs,
    breaks: &[as_extracted, ignored_failure, untested, unlisted_trial, no_exe, wide_row],
};
