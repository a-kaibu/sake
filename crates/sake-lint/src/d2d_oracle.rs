//! d2d1.dll の関数は、全て Windows 実機の出力をオラクルに持つ。
//!
//! Direct2D の関数の値は float のビットまで実機の出力と照らして決めた。関数を crates/sake/src/win/d2d1/ の表 (`api!(D2d1, "名前"`)
//! へ足して、呼ぶゲストを足さないと、その関数は Windows と照らさないまま動く。ここは、表の全ての関数を golden のある
//! guest/d2d*.c が呼び、guest/d2d1.def が書き出すことを確かめる。

use crate::{Repo, Report, Rule};

/// d2d1.dll の実装。
const SOURCES: &str = "crates/sake/src/win/d2d1/";
/// 表の一行の始まり。
const ROW: &str = "api!(D2d1, \"";
/// d2d1 の書き出しの一覧。
const DEF: &str = "guest/d2d1.def";

/// golden (空でない) のある guest/d2d*.c の中身。
fn measured(repo: &Repo) -> Vec<&str> {
    let mut guests = Vec::new();
    for (path, text) in repo.under("guest/", ".c") {
        let Some(name) = path.strip_prefix("guest/").and_then(|name| name.strip_suffix(".c")) else { continue };
        let golden = format!("guest/{name}.golden");
        if name.starts_with("d2d") && repo.has(&golden) && !repo.text(&golden).is_empty() {
            guests.push(text);
        }
    }
    guests
}

/// 表の全ての関数を golden のあるゲストが呼び、d2d1.def が書き出す。
fn d2d_oracle(repo: &Repo, report: &mut Report) {
    let guests = measured(repo);
    let def = if repo.has(DEF) { repo.text(DEF) } else { "" };
    let mut rows = 0usize;
    for (path, text) in repo.under(SOURCES, ".rs") {
        for (at, line) in text.lines().enumerate() {
            let Some((name, _)) = line.trim_start().strip_prefix(ROW).and_then(|rest| rest.split_once('"')) else { continue };
            rows = rows.saturating_add(1);
            let at = at.saturating_add(1);
            if !guests.iter().any(|guest| guest.contains(&format!("{name}("))) {
                report.add(path, at, format!("`{name}` を golden のある guest/d2d*.c が呼ばない (Windows 実機のオラクルが無い)"));
            }
            if !def.lines().any(|line| line.trim().split('@').next() == Some(name)) {
                report.add(path, at, format!("`{name}` が {DEF} に無い (ゲストが import できない)"));
            }
        }
    }
    if rows == 0 {
        report.add(SOURCES, 1, "d2d1 の関数の表の行が見つからない (書き方が変わったならこの規則も直す)");
    }
}

/// 自己試験: 測っていない関数を表へ足す。
fn unmeasured(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/d2d1/api.rs", |text| text.replace("    api!(D2d1, \"D2D1Tan\"", "    api!(D2d1, \"D2D1ComputeMaximumScaleFactor\", tan),\n    api!(D2d1, \"D2D1Tan\""));
}

/// 自己試験: ゲストから呼び出しを消す。
fn uncalled(repo: &mut Repo) {
    repo.edit("guest/d2dmath.c", |text| text.replace("D2D1Vec3Length(", "vector_length("));
}

/// 自己試験: golden を消す。
fn no_golden(repo: &mut Repo) {
    repo.remove("guest/d2dmath.golden");
}

/// 自己試験: 書き出しの一覧から消す。
fn unlisted(repo: &mut Repo) {
    repo.edit(DEF, |text| text.replace("D2D1SinCos@12\n", ""));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "d2d-oracle",
    kind: crate::Kind::Ledger,
    about: "d2d1.dll の関数 (win/d2d1/ の表) は全て、Windows 実機の golden のある guest/d2d*.c が呼び、guest/d2d1.def が書き出す",
    check: d2d_oracle,
    breaks: &[unmeasured, uncalled, no_golden, unlisted],
};
