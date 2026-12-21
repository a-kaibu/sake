//! ゲストのバッファに触れられなかった関数の最後のエラーは `WinError::of_buffer` だけが決める。見張りの
//! ページ (PAGE_GUARD) の受け取り先は ERROR_NOACCESS でなく STATUS_GUARD_PAGE_VIOLATION になる
//! (guest/guard.golden の api_out.error) ので、ERROR_NOACCESS を直に書くと見張りのページで Windows と違う。
//! 名前の付いた値 (`WinError::NOACCESS`・`WinError::GUARD_PAGE_VIOLATION`) は error.rs の外から見えない
//! ので、ここでは数で書いて型の囲いを抜ける形 (`WinError(998)` など) を止める。

use crate::{Repo, Report, Rule};

/// 値を作ってよいファイル。
const ERROR_RS: &str = "crates/sake/src/win/error.rs";
/// 囲った値: ERROR_NOACCESS と STATUS_GUARD_PAGE_VIOLATION。
const GUARDED: [u64; 2] = [998, 0x8000_0001];

/// `WinError(` の後の整数の字句の値。
fn literal(text: &str) -> Option<u64> {
    let end = text.find(')')?;
    let digits: String = text[..end].trim().chars().filter(|c| *c != '_').collect();
    let digits = digits.trim_end_matches("u32");
    match digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0X")) {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => digits.parse().ok(),
    }
}

/// ERROR_NOACCESS・STATUS_GUARD_PAGE_VIOLATION を数で作らない。
pub fn buffer_errors(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/sake/", ".rs") {
        if path == ERROR_RS {
            continue;
        }
        for (number, line) in (1..).zip(text.lines()) {
            for (at, _) in line.match_indices("WinError(") {
                let rest = line[at..].strip_prefix("WinError(").unwrap_or_default();
                if literal(rest).is_some_and(|value| GUARDED.contains(&value)) {
                    report.add(path, number, "ERROR_NOACCESS・STATUS_GUARD_PAGE_VIOLATION を数で作っている (触れられなかったバッファは WinError::of_buffer、他の場面は error.rs に名前の付いた値を足す)");
                }
            }
        }
    }
}

/// 自己試験: 触れられなかったバッファに ERROR_NOACCESS を十進で書く。
pub(crate) fn decimal_noaccess(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/find.rs", |text| text.replacen("WinError::CLOSED_FIND", "WinError(998)", 1));
}

/// 自己試験: 見張りの値を十六進で書く。
pub(crate) fn hex_guard(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/find.rs", |text| text.replacen("WinError::CLOSED_FIND", "WinError(0x8000_0001)", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "buffer-errors",
    kind: crate::Kind::Structure,
    about: "ERROR_NOACCESS・STATUS_GUARD_PAGE_VIOLATION の最後のエラーは error.rs の外で数から作らない (触れられなかったバッファは WinError::of_buffer)",
    check: buffer_errors,
    breaks: &[decimal_noaccess, hex_guard],
};
