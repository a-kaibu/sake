//! 日本語版 Windows 実機の出力 (guest/*.ja-golden) の置き場所。
//!
//! guest/*.ja-golden は CI の Windows 実機 (1252) では出し直せないので scripts/ci/windows.sh に載せず、
//! sake-testkit が `JapaneseGolden` の型で持つ (sake を 932 で動かして比べる)。

use crate::{Repo, Report, Rule};

/// 試験のゲスト。
const TESTKIT_RS: &str = "crates/sake-testkit/src/lib.rs";
/// CI の Windows 実機と比べるゲストの一覧。
const WINDOWS_SH: &str = "scripts/ci/windows.sh";

/// 日本語版 Windows 実機の出力は 932 で比べ、CI の Windows 実機とは比べない。
pub(crate) fn japanese_goldens(repo: &Repo, report: &mut Report) {
    let listed = repo.text(WINDOWS_SH).lines().find(|line| line.starts_with("guests=(")).unwrap_or("");
    let testkit = repo.text(TESTKIT_RS);
    for (path, _) in repo.under("guest/", ".ja-golden") {
        let name = path.trim_start_matches("guest/").trim_end_matches(".ja-golden");
        if listed.split([' ', '(', ')']).any(|guest| guest == name) {
            report.add(WINDOWS_SH, 1, format!("{path} は日本語版 Windows 実機の出力なので、CI の Windows 実機 (1252) と比べない"));
        }
        if !testkit.contains(&format!("JapaneseGolden(include_bytes!(\"../../../{path}\"))")) {
            report.add(TESTKIT_RS, 1, format!("{path} を JapaneseGolden の型で持っていない (932 で比べる)"));
        }
    }
}

/// 規則 ja-goldens と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "ja-goldens",
    kind: crate::Kind::Ledger,
    about: "日本語版 Windows 実機の出力 (guest/*.ja-golden) は sake-testkit が JapaneseGolden の型で持って 932 で比べ、CI の Windows 実機 (1252) とは比べない",
    check: japanese_goldens,
    breaks: &[
        |repo| repo.edit(WINDOWS_SH, |text| text.replacen("guests=(", "guests=(sjispath ", 1)),
        |repo| repo.edit(TESTKIT_RS, |text| text.replace("JapaneseGolden(include_bytes!(\"../../../guest/sjispath.ja-golden\"))", "JapaneseGolden(b\"\")")),
    ],
};
