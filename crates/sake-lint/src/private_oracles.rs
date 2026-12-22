//! 規則 `private-oracles`: 人の使う機械 (日本語版 Windows 実機) の出力の写しに、利用者のフォルダの道筋が混ざっていない。
//!
//! リポジトリは公開なので、利用者のフォルダの道筋 (利用者の名前を含む) は載せない。書体の一覧を書くゲストは、利用者が自分で入れた書体の
//! 道筋と名前を書いたことがある (2026-12-22、guest/dwkey.c)。ゲストの側で機械の一部でないものを除く (guest/dwpath.h の `own_font`)。

use crate::{Repo, Report, Rule};

/// 人の使う機械の出力の写しの名前の終わり。
const ORACLES: [&str; 2] = [".ja-golden", "ja.txt"];

/// 利用者のフォルダの道筋の書き方 (小文字)。ゲストは `\` を、そのまま・二つ重ねて・番号で書く。
const HOMES: [&str; 4] = [r"c:\users\", r"c:\\users\\", r"c:\u005cusers", "c:/users/"];

/// 日本語版 Windows 実機の出力の写しに、利用者のフォルダの道筋が無い。
pub(crate) fn private_oracles(repo: &Repo, report: &mut Report) {
    for (path, text) in ORACLES.into_iter().flat_map(|suffix| repo.under("guest/", suffix)) {
        for (at, line) in text.lines().enumerate() {
            let line = line.to_ascii_lowercase();
            if HOMES.iter().any(|home| line.contains(home)) {
                report.add(path, at.saturating_add(1), "利用者のフォルダの道筋が実機の出力に混ざっている: ゲストで機械の一部でないものを除いて測り直す");
            }
        }
    }
}

/// 規則と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "private-oracles",
    kind: crate::Kind::Ledger,
    about: "guest/ の日本語版 Windows 実機の出力の写し (ja-golden・日本語版の表) に、利用者のフォルダ (C:\\Users) の道筋が無い",
    check: private_oracles,
    breaks: &[
        |repo| repo.edit("guest/dwkey.ja-golden", |text| format!("{text}C:\\Users\\someone\\A.TTF\r\n")),
        |repo| repo.edit("guest/dwfonts.ja-golden", |text| format!("{text}path=C:\\u005cUSERS\\u005cSOMEONE\r\n")),
        |repo| repo.edit("guest/strkindja.txt", |text| format!("{text}\"C:\\\\Users\\\\someone\"\n")),
        |repo| repo.edit("guest/dwobj.ja-golden", |text| format!("{text}c:/users/someone\r\n")),
    ],
};
