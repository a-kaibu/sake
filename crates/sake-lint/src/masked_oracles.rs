//! 規則 `masked-oracles`: 実機の出力の写し (guest/ の golden と表) に、CI のログの伏せ字が混ざっていない。
//!
//! GitHub Actions はログの中の `利用者:合言葉@` の形の URL を `***` に置き換える。ログから写した URL の関数の格子の出力は 858 行の
//! うち 178 行がこれで壊れていた (2026-12-22)。伏せ字のある写しと照らすと、正しい実装が実機と違うことになる。

use crate::{Repo, Report, Rule};

/// GitHub Actions の伏せ字。
const MASK: &str = "***";

/// 伏せ字でない並び: URL の文字の格子 (guest/urlchars.h) は、入れた文字と同じ所を `*` と書くので、`/` の行の `file:///` は
/// `file:***`、`w` の行の `http://www` は `http://***` になる。伏せ字は URL をスキームの初めから隠すので、スキームは前に残らない。
const SWEPT: [&str; 3] = ["file:***", "http:***", "http://***"];

/// 実機の出力の写しの名前の終わり。
const ORACLES: [&str; 3] = [".golden", ".ja-golden", "ja.txt"];

/// 行に伏せ字があるか ([`SWEPT`] は伏せ字でない)。
fn masked(line: &str) -> bool {
    let rest = SWEPT.into_iter().fold(line.to_owned(), |rest, swept| rest.replace(swept, ""));
    rest.contains(MASK)
}

/// 実機の出力の写しに伏せ字が無い。
pub(crate) fn masked_oracles(repo: &Repo, report: &mut Report) {
    for (path, text) in ORACLES.into_iter().flat_map(|suffix| repo.under("guest/", suffix)) {
        for (at, _) in text.lines().enumerate().filter(|(_, line)| masked(line)) {
            report.add(path, at.saturating_add(1), "CI のログの伏せ字 *** が実機の出力に混ざっている: 出力のファイルか 808 の出力の SHA-256 と合わせて元の字に戻す");
        }
    }
}

/// 規則と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "masked-oracles",
    kind: crate::Kind::Ledger,
    about: "guest/ の実機の出力の写し (golden・ja-golden・日本語版の表) に、GitHub Actions がログで URL の合言葉を伏せた *** が無い",
    check: masked_oracles,
    breaks: &[
        |repo| repo.edit("guest/strgridw.golden", |text| text.replacen("sa1=", "***=", 1)),
        |repo| repo.edit("guest/strgrid.ja-golden", |text| format!("{text}***\r\n")),
        |repo| repo.edit("guest/urlcharsw.golden", |text| text.replacen("ftp://u:p@", "***", 1)),
        |repo| repo.edit("guest/strkindja.txt", |text| text.replacen("kind", "***", 1)),
    ],
};
