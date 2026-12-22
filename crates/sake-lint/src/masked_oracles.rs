//! 規則 `masked-oracles`: 実機の出力の写し (guest/ の golden と表) に、CI のログの伏せ字が混ざっていない。
//!
//! GitHub Actions はログの中の `利用者:合言葉@` の形の URL を `***` に置き換える。ログから写した guest/urlgrid.golden は 858 行の
//! うち 178 行がこれで壊れていた (2026-12-22)。伏せ字のある写しと照らすと、正しい実装が実機と違うことになる。

use crate::{Repo, Report, Rule};

/// GitHub Actions の伏せ字。
const MASK: &str = "***";

/// 実機の出力の写しの名前の終わり。
const ORACLES: [&str; 3] = [".golden", ".ja-golden", "ja.txt"];

/// 実機の出力の写しに伏せ字が無い。
pub(crate) fn masked_oracles(repo: &Repo, report: &mut Report) {
    for (path, text) in ORACLES.into_iter().flat_map(|suffix| repo.under("guest/", suffix)) {
        for (at, _) in text.lines().enumerate().filter(|(_, line)| line.contains(MASK)) {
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
        |repo| repo.edit("guest/urlgridw.golden", |text| text.replacen("http://u:p@h", "***h", 1)),
        |repo| repo.edit("guest/strgrid.ja-golden", |text| format!("{text}***\r\n")),
        |repo| repo.edit("guest/strkindja.txt", |text| text.replacen("kind", "***", 1)),
    ],
};
