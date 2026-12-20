//! 日本語版 Windows 実機の出力 (guest/*.ja-golden) の置き場所。
//!
//! guest/*.ja-golden は CI の Windows 実機 (1252) では出し直せないので、sake-testkit が `JapaneseGolden` の型で持つ
//! (sake を 932 で動かして比べる)。guest/guests.toml で golden = true のゲストは、CI が出し直して比べる 1252 の
//! guest/<名前>.golden を別に持ち、ja-golden はそれと違う (同じなら 932 で比べる意味が無い)。

use crate::guests::GUESTS_TOML;
use crate::{Repo, Report, Rule};

/// 試験のゲスト。
const TESTKIT_RS: &str = "crates/sake-testkit/src/lib.rs";

/// 日本語版 Windows 実機の出力は 932 で比べ、CI の Windows 実機とは比べない。
pub(crate) fn japanese_goldens(repo: &Repo, report: &mut Report) {
    let guests = crate::guests::listed(repo, report);
    let testkit = repo.text(TESTKIT_RS);
    for (path, text) in repo.under("guest/", ".ja-golden") {
        let name = path.trim_start_matches("guest/").trim_end_matches(".ja-golden");
        if let Some((at, _)) = guests.iter().find(|(_, guest)| guest.golden && guest.name == name) {
            let western = format!("guest/{name}.golden");
            if !repo.has(&western) {
                report.add(GUESTS_TOML, *at, format!("{path} は日本語版 Windows 実機の出力なので、CI の Windows 実機 (1252) と比べる {western} が別に要る"));
            } else if repo.text(&western) == text {
                report.add(path, 1, format!("{path} が {western} と同じ (932 で比べる意味が無いので消す)"));
            }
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
        |repo| repo.edit(GUESTS_TOML, |text| text.replace("name = \"sjispath\"\n", "name = \"sjispath\"\ngolden = true\n")),
        |repo| repo.edit(TESTKIT_RS, |text| text.replace("JapaneseGolden(include_bytes!(\"../../../guest/sjispath.ja-golden\"))", "JapaneseGolden(b\"\")")),
        |repo| {
            let western = repo.text("guest/mbcs.golden").to_owned();
            repo.edit("guest/mbcs.ja-golden", |_| western);
        },
    ],
};
