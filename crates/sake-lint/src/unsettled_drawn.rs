//! 規則 unsettled-drawn: 画素が Windows と違うのでゲストが書かない絵の番号 (`unsettled[]`) は、測った規則の文書の表と同じ。文書に無い番号で差を
//! 隠すことも、ゲストから消えた番号が文書に残ることも無い。

use std::collections::BTreeSet;

use crate::{Repo, Report, Rule};

/// 番号の並びの宣言の書き出し。
const LIST: &str = "unsettled[] = {";
/// 番号の表を持つ文書。
const MEASURED: &str = "docs/measured/d3d8.md";

/// ゲストの `text` の、書かない絵の番号の並びの行と番号。
fn skipped(text: &str) -> Option<(usize, BTreeSet<&str>)> {
    text.lines().enumerate().find_map(|(at, line)| {
        let (_, rest) = line.split_once(LIST)?;
        let (numbers, _) = rest.split_once('}')?;
        Some((at.saturating_add(1), numbers.split(',').map(str::trim).filter(|number| !number.is_empty()).collect()))
    })
}

/// 文書 `text` の表の、ゲスト `guest` の行の番号。
fn recorded<'a>(text: &'a str, guest: &str) -> BTreeSet<&'a str> {
    let head = format!("| {guest} | ");
    text.lines().filter_map(|line| line.strip_prefix(&head)?.split(" | ").next()).flat_map(|numbers| numbers.split('・')).collect()
}

/// 書かない絵の番号は、文書の表の番号と同じ。
fn unsettled_drawn(repo: &Repo, report: &mut Report) {
    let measured = repo.text(MEASURED);
    for (path, text) in repo.under("guest/", ".c") {
        let Some(guest) = path.strip_prefix("guest/").and_then(|name| name.strip_suffix(".c")) else { continue };
        let (line, numbers) = skipped(text).unwrap_or((1, BTreeSet::new()));
        for number in numbers.symmetric_difference(&recorded(measured, guest)) {
            report.add(path, line, format!("絵の番号 {number} が、書かない並び (unsettled) と {MEASURED} の表の片方にしか無い"));
        }
    }
}

/// 自己試験: 違う絵を、文書に書かずに試験から外す。
fn hiding(repo: &mut Repo) {
    repo.edit("guest/d3d8rules.c", |text| text.replacen(LIST, "unsettled[] = {0x7, ", 1));
}

/// 自己試験: 直した絵の番号を、文書にだけ残す。
fn stale(repo: &mut Repo) {
    repo.edit("guest/d3d8scene.c", |text| text.replacen("unsettled[] = {0x28, ", LIST, 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "unsettled-drawn",
    kind: crate::Kind::Structure,
    about: "ゲストが書かない絵の番号 (unsettled) は、実機との差を記す docs/measured/d3d8.md の表の番号と同じ",
    check: unsettled_drawn,
    breaks: &[hiding, stale],
};
