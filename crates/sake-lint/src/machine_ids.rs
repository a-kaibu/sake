//! 規則 `machine-ids`: 測った Windows 機の装置の識別を、sake の機械の答えに写さない。
//!
//! PnP の装置の番号の `SUBSYS_` (基板の作り手と型) は、測った人の機械の一台を指す。sake の機械は Windows に入っている汎用の
//! 装置 (Microsoft Basic Display Adapter と Microsoft Basic Render Driver) を持ち、どちらの番号にも `SUBSYS_` は無い。

use crate::{Repo, Report, Rule};

/// 基板の作り手と型の欄の始まり。
const BOARD: &str = "SUBSYS_";
/// 見る場所。
const PLACES: [(&str, &str); 6] = [
    ("crates/sake/src/", ".rs"),
    ("docs/", ".md"),
    ("docs/", ".toml"),
    ("guest/", ".c"),
    ("guest/", ".golden"),
    ("scripts/", ".diff"),
];

/// `line` に、16 進の値の付いた `SUBSYS_` があるか。
fn names_a_board(line: &str) -> bool {
    line.split(BOARD).skip(1).any(|rest| rest.bytes().take_while(u8::is_ascii_hexdigit).count() >= 8)
}

/// 装置の答えと記録に、基板を指す番号が無い。
fn machine_ids(repo: &Repo, report: &mut Report) {
    for (prefix, suffix) in PLACES {
        for (path, text) in repo.under(prefix, suffix) {
            for (at, line) in text.lines().enumerate() {
                if names_a_board(line) {
                    report.add(path, at.saturating_add(1), "測った機械の装置の番号 (SUBSYS_) がある。sake の機械の装置は Windows に入っている汎用のもの");
                }
            }
        }
    }
}

/// 規則 machine-ids と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "machine-ids",
    kind: crate::Kind::Structure,
    about: "測った Windows 機の基板を指す装置の番号 (SUBSYS_ と 16 進 8 桁) を、sake の答え・ゲスト・記録に書かない",
    check: machine_ids,
    breaks: &[
        |repo| repo.edit("crates/sake/src/win/user32/display/devices.rs", |text| text.replacen(r"MONITOR\\MSH062E", r"PCI\VEN_1234&DEV_5678&SUBSYS_9ABCDEF0&REV_A1", 1)),
        |repo| repo.append("docs/measured/user32.md", "\n- 装置の番号は PCI\\VEN_1234&DEV_5678&SUBSYS_9abcdef0。\n"),
    ],
};
