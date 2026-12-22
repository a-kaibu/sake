//! masu から移した関数の表は、Windows 実機で測ったゲストをオラクルに持つ。
//!
//! masu の実装は実機と照らしていないものがあるので、sake へは実機の答えに合わせて書き直した。表に関数を足すだけだと、その関数は
//! Windows と照らさないまま動く。ここは、[`PORTED`] の表の全ての関数をその行のゲストのどれかが宣言の外で呼び、DLL の
//! 書き出しの一覧 (guest/*.def) に載り、ゲストの golden が在ることを確かめる。masu から表を移すときは [`PORTED`] に行を足す。

use crate::{Repo, Report, Rule};

/// 移した関数の表と、その DLL の書き出しの一覧と、測ったゲスト (拡張子の無い名前)。
struct Ported {
    table: &'static str,
    def: &'static str,
    guests: &'static [&'static str],
}

/// 移した表の全て。
const PORTED: [Ported; 3] = [
    Ported { table: "crates/sake/src/win/ole32/guidtext.rs", def: "guest/ole32.def", guests: &["guidtext"] },
    Ported { table: "crates/sake/src/win/ole32/malloc.rs", def: "guest/ole32.def", guests: &["guidtext", "shmalloc"] },
    Ported { table: "crates/sake/src/win/ws2_32/address.rs", def: "guest/ws2_32.def", guests: &["netaddr"] },
];

/// 表の関数の名前 (`api!(Dll, "名前"` の名前) と行。
pub(crate) fn table_names(text: &str) -> Vec<(usize, &str)> {
    let mut names = Vec::new();
    for (at, line) in text.lines().enumerate() {
        if let Some(rest) = line.trim_start().strip_prefix("api!(")
            && let Some((_, rest)) = rest.split_once(", \"")
            && let Some((name, _)) = rest.split_once('"')
        {
            names.push((at.saturating_add(1), name));
        }
    }
    names
}

/// 書き出しの一覧 `def` に関数 `name` が在るか。
pub(crate) fn exported(def: &str, name: &str) -> bool {
    def.lines().any(|line| line.trim().split('@').next() == Some(name))
}

/// ゲストの本文 `text` が `name` を呼ぶか、呼ぶ手続きへ渡すか (宣言の `IMPORT` の行、注釈と文字列の中、他の名前の一部は数えない)。
fn calls(text: &str, name: &str) -> bool {
    text.lines().filter(|line| !line.starts_with("IMPORT") && !line.starts_with(" *")).any(|line| {
        line.match_indices(name).any(|(at, _)| {
            let before = line.get(..at).and_then(|head| head.chars().next_back());
            let after = line.get(at.saturating_add(name.len())..).unwrap_or("");
            after.starts_with(['(', ',', ')']) && !before.is_some_and(|unit| unit.is_ascii_alphanumeric() || unit == '_' || unit == '"')
        })
    })
}

/// 移した表の全ての関数を測ったゲストが呼び、書き出しの一覧に載り、golden が在る。
fn ported(repo: &Repo, report: &mut Report) {
    for row in &PORTED {
        if !repo.has(row.table) {
            report.add(row.table, 1, "移した関数の表が無い");
            continue;
        }
        let names = table_names(repo.text(row.table));
        if names.is_empty() {
            report.add(row.table, 1, "移した関数の表に関数が無い");
        }
        let sources: Vec<String> = row.guests.iter().map(|guest| format!("guest/{guest}.c")).collect();
        let texts: Vec<&str> = sources.iter().filter(|path| repo.has(path)).map(|path| repo.text(path)).collect();
        let def = if repo.has(row.def) { repo.text(row.def) } else { "" };
        for (at, name) in names {
            // COM のメソッド (`IMalloc::Alloc`) は書き出しでなく、ゲストは表の欄を通して呼ぶ。
            if name.contains("::") {
                continue;
            }
            if !texts.iter().any(|text| calls(text, name)) {
                report.add(row.table, at, format!("`{name}` を {} が呼ばない (Windows 実機のオラクルが無い)", sources.join("・")));
            }
            if !exported(def, name) {
                report.add(row.table, at, format!("`{name}` が {} に無い (ゲストが import できない)", row.def));
            }
        }
        for guest in row.guests {
            let golden = format!("guest/{guest}.golden");
            if !repo.has(&golden) {
                report.add(row.table, 1, format!("{golden} が無い (ゲストを Windows 実機で測った出力)"));
            }
        }
    }
}

/// 自己試験: ゲストから関数の呼び出しを消す (宣言は残る)。
fn uncalled(repo: &mut Repo) {
    repo.edit("guest/netaddr.c", |text| text.replace("WSASetLastError(-1);", "SetLastError(-1);").replace("WSASetLastError(10035);", "SetLastError(10035);"));
}

/// 自己試験: 測っていない関数を表へ足す。
fn unmeasured(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/ole32/guidtext.rs", |text| {
        text.replace("    api!(Ole32, \"IsEqualGUID\"", "    api!(Ole32, \"ProgIDFromCLSID\", string_from_clsid),\n    api!(Ole32, \"IsEqualGUID\"")
    });
}

/// 自己試験: 書き出しの一覧から消す。
fn unexported(repo: &mut Repo) {
    repo.edit("guest/ole32.def", |text| text.replace("IIDFromString@8\n", ""));
}

/// 自己試験: golden を消す。
fn no_golden(repo: &mut Repo) {
    repo.remove("guest/guidtext.golden");
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "ported-measured",
    kind: crate::Kind::Ledger,
    about: "masu から移した関数の表 (ported.rs の PORTED) は、全ての関数を Windows 実機で測ったゲストが呼び、DLL の書き出しの一覧に載り、golden が在る",
    check: ported,
    breaks: &[uncalled, unmeasured, unexported, no_golden],
};
