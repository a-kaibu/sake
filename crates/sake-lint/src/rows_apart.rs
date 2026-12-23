//! DLL を足すたびに書き足す一覧は、一行に一つの項目を並べる。
//!
//! 一覧を一行に詰めるか、項目の数を型に書くと、別の DLL を足した二つの PR は必ず衝突し、片方が CI をやり直す (2026-12-22 から三度続けて
//! 十四の PR が待った)。一行に一つなら、scripts/ci/ledgers.py が両方の足した行を残す。

use crate::{Repo, Report, Rule};

const MERGER: &str = "scripts/ci/ledgers.py";
const PROCS: &str = "crates/sake/src/win/procs/mod.rs";
const API: &str = "crates/sake/src/win/api.rs";
const LEFT: &str = "crates/sake/src/win/companions/left.rs";
/// 一覧のあるファイルと、その項目の書き出し。
const LISTS: [(&str, &str); 5] = [("crates/sake/src/win/companions.rs", "    (\""), (API, " Dll::"), (LEFT, "Dll::"), (PROCS, ": _"), ("crates/sake/src/win/ole32/com.rs", "&crate::win::")];
/// 項目の数を型に書いた一覧の書き出し。
const COUNTED: [(&str, &str); 3] =
    [(API, "ALL: [Dll;"), ("crates/sake/src/win/ole32/com.rs", "INTERFACES: [&Interface;"), ("crates/sake/src/win/companions.rs", "CLOSURES: [(")];

fn rows_apart(repo: &Repo, report: &mut Report) {
    for (path, item) in LISTS {
        if !repo.text(MERGER).contains(&format!("    \"{path}\": Rows(),\n")) {
            report.add(MERGER, 1, format!("{path} に両方が足した行を残さない (LEDGERS の Rows)"));
        }
        for (at, line) in repo.text(path).lines().enumerate() {
            if !line.trim_start().starts_with("//") && line.matches(item).count() > 1 {
                report.add(path, at.saturating_add(1), "一覧の項目を一行に二つ以上書いている (別の DLL を足した PR どうしが衝突する)。一行に一つ書く");
            }
        }
    }
    for (path, counted) in COUNTED {
        if let Some((at, _)) = repo.text(path).lines().enumerate().find(|(_, line)| line.contains(counted)) {
            report.add(path, at.saturating_add(1), "項目の数を型に書いている (別の項目を足した PR どうしが、数の行で衝突する)。`&[..]` にする");
        }
    }
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "rows-apart",
    kind: crate::Kind::Structure,
    about: "DLL と COM のインターフェイスの一覧は、一行に一つの項目で、項目の数を書かず、合流の道具 (scripts/ci/ledgers.py) が両方の足した行を残す",
    check: rows_apart,
    breaks: &[
        |repo| repo.edit(LEFT, |text| text.replace("\n        | Dll::Appcore\n", " | Dll::Appcore\n")),
        |repo| repo.edit(PROCS, |text| text.replace("core: _,\n            kernel32: _,", "core: _, kernel32: _,")),
        |repo| repo.edit(API, |text| text.replace("ALL: &'static [Dll]", "ALL: [Dll; 50]")),
        |repo| repo.edit("crates/sake/src/win/companions.rs", |text| text.replace("CLOSURES: &[(&str, &[&str])]", "CLOSURES: [(&str, &[&str]); 80]")),
        |repo| repo.edit(MERGER, |text| text.replace("api.rs\": Rows()", "api.rs\": Items()")),
    ],
};
