//! 床と天井への除算は `win/division.rs` の一つだけ (構造レビュー 86fb192 P1-4)。
//!
//! 同じ除算を場所ごとに書くと、負の値や負の除数での丸めの向きが場所ごとに違ってしまう (`div_euclid` は除数が負なら
//! 床でも天井でもない)。床は `floor_div`、天井は `ceil_div` を使い、それぞれ Kani の証明と試験を一か所に持つ。
//! ここは `div_euclid` の呼び出しと、名前に floor・ceil と div を含む関数の定義を division.rs の外で探す。

use crate::{Repo, Report, Rule};

/// 床と天井への除算を置く所。
const DIVISION_RS: &str = "crates/sake/src/win/division.rs";

/// 名前が丸めの除算の関数か (`floor_div`・`ceil_div128`・`div_floor` など)。
fn rounding_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("div") && (lower.contains("floor") || lower.contains("ceil"))
}

/// 床と天井への除算は win/division.rs だけが書く。
fn rounding_division(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/src/", ".rs") {
        if path == DIVISION_RS {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if code.contains("div_euclid(") {
                report.add(path, at.saturating_add(1), "div_euclid で丸める (除数が負なら床でも天井でもない。win/division.rs の floor_div・ceil_div を使う)");
            }
            let defined = code.split("fn ").skip(1).filter_map(|rest| rest.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).next());
            for name in defined.filter(|name| rounding_name(name)) {
                report.add(path, at.saturating_add(1), format!("丸めの除算 {name} を {DIVISION_RS} の外で定義している (floor_div・ceil_div を使う)"));
            }
        }
    }
}

/// 規則 rounding-division と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "rounding-division",
    kind: crate::Kind::Structure,
    about: "床と天井への除算は win/division.rs の floor_div・ceil_div だけ (場所ごとの除算は負の値で丸めの向きがずれる)",
    check: rounding_division,
    breaks: &[
        |repo| repo.append("crates/sake/src/win/gdi32/wide.rs", "\nfn div_floor64(a: i64, b: i64) -> i64 {\n    a / b\n}\n"),
        |repo| repo.edit("crates/sake/src/win/gdi32/text/truetype.rs", |text| text.replacen("floor_div(r.checked_add(32)?, 64)", "r.checked_add(32)?.div_euclid(64)", 1)),
    ],
};
