//! 地域の情報の表 (crates/sake/src/win/kernel32/nls_table.rs) は、Windows 実機で測った出力
//! (guest/lcdump.golden) の写しである。表の一行を手で直すと、測った値と食い違う。
//!
//! golden の各行 (`en.0x00000014=0x00000002 data=2400`) の種類・地域について、表の値の種類
//! (Value・ClearsError・InvalidFlags) とバイトが同じこと、表に golden に無い種類が無いことを確かめる。

use std::collections::BTreeMap;

use crate::{Repo, Report, Rule};

/// 表。
const TABLE: &str = "crates/sake/src/win/kernel32/nls_table.rs";
/// 測った出力。
const GOLDEN: &str = "guest/lcdump.golden";

/// 一つの値 (表の書き方のまま: 種類の名前と 16 進のバイト)。
type Entry = (String, String);

/// `b"..."` のバイトを 16 進にする。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めない逃がし字なら `None`
/// - 後: バイトの 16 進
fn hex_of_literal(literal: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = literal.chars();
    while let Some(c) = chars.next() {
        let byte = match c {
            '\\' => match chars.next()? {
                'x' => u8::from_str_radix(&[chars.next()?, chars.next()?].iter().collect::<String>(), 16).ok()?,
                '\\' => b'\\',
                '"' => b'"',
                _ => return None,
            },
            _ => u8::try_from(u32::from(c)).ok()?,
        };
        out.push_str(&format!("{byte:02x}"));
    }
    Some(out)
}

/// 表の書き方の一つの値 (`Entry::Value(b"..")`)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めなければ `None`
/// - 後: 種類の名前と 16 進のバイト
fn entry_of(text: &str) -> Option<Entry> {
    let text = text.trim().strip_prefix("Entry::")?;
    if text == "InvalidFlags" {
        return Some(("InvalidFlags".to_owned(), String::new()));
    }
    let (kind, rest) = text.split_once("(b\"")?;
    Some((kind.to_owned(), hex_of_literal(rest.strip_suffix("\")")?)?))
}

/// 表の行 (`    (0x0014, Entry::Value(b"$\x00"), Entry::Value(b"\\\x00")),`) を、(地域, 種類) から値へ。
///
/// # 契約
/// - 前: なし
/// - 後: 読めた行の値。読めない行の番号
fn table(text: &str) -> (BTreeMap<(String, u32), Entry>, Vec<usize>) {
    let mut found = BTreeMap::new();
    let mut broken = Vec::new();
    for (at, line) in text.lines().enumerate() {
        let Some(row) = line.trim().strip_prefix("(0x").and_then(|row| row.strip_suffix("),")) else { continue };
        let parsed = row.split_once(", Entry::").and_then(|(kind, rest)| {
            let kind = u32::from_str_radix(kind, 16).ok()?;
            let split = rest.find("), Entry::").map(|end| end.saturating_add(1)).or_else(|| rest.find(", Entry::"))?;
            let (english, japanese) = rest.split_at(split);
            let english = entry_of(&format!("Entry::{english}"))?;
            let japanese = entry_of(japanese.strip_prefix(", ")?)?;
            Some((kind, english, japanese))
        });
        match parsed {
            Some((kind, english, japanese)) => {
                found.insert(("en".to_owned(), kind), english);
                found.insert(("ja".to_owned(), kind), japanese);
            }
            None => broken.push(at.saturating_add(1)),
        }
    }
    (found, broken)
}

/// golden の行を、(地域, 種類) から値へ。
///
/// # 契約
/// - 前: なし
/// - 後: 種類の行の値 (error=0 は ClearsError、関数の値 0 は InvalidFlags)
fn golden(text: &str) -> BTreeMap<(String, u32), Entry> {
    let mut found = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        let Some((locale, rest)) = line.split_once(".0x") else { continue };
        if locale != "en" && locale != "ja" {
            continue;
        }
        let Some((kind, rest)) = rest.split_once('=') else { continue };
        let Ok(kind) = u32::from_str_radix(kind, 16) else { continue };
        let data = rest.split_once(" data=").map_or(String::new(), |(_, data)| data.to_owned());
        let entry = if rest.starts_with("0x00000000") {
            ("InvalidFlags".to_owned(), String::new())
        } else if rest.contains(" error=0x00000000") {
            ("ClearsError".to_owned(), data)
        } else {
            ("Value".to_owned(), data)
        };
        found.insert((locale.to_owned(), kind), entry);
    }
    found
}

/// 地域の情報の表が、測った出力と同じ。
pub fn nls_table(repo: &Repo, report: &mut Report) {
    let (table, broken) = table(repo.text(TABLE));
    for at in broken {
        report.add(TABLE, at, "表の行を読めない (`(0x種類, Entry::.., Entry::..),` の形で書く)");
    }
    let golden = golden(repo.text(GOLDEN));
    if golden.is_empty() {
        report.add(GOLDEN, 1, "地域の情報を測った出力が無い");
    }
    for (key, entry) in &golden {
        match table.get(key) {
            Some(written) if written == entry => {}
            Some(_) => report.add(TABLE, 1, format!("{}.0x{:04X} の値が {GOLDEN} の測った値と違う", key.0, key.1)),
            None => report.add(TABLE, 1, format!("{}.0x{:04X} が表に無い ({GOLDEN} で測った)", key.0, key.1)),
        }
    }
    for key in table.keys() {
        if !golden.contains_key(key) {
            report.add(TABLE, 1, format!("{}.0x{:04X} は {GOLDEN} で測っていない", key.0, key.1));
        }
    }
}

/// 自己試験: 日本語の通貨の記号を手で変える。
fn edited_value(repo: &mut Repo) {
    repo.edit(TABLE, |text| text.replacen("Entry::Value(b\"\\\\\\x00\")", "Entry::Value(b\"Y\\x00\")", 1));
}

/// 自己試験: 測っていない種類を足す。
fn unmeasured_row(repo: &mut Repo) {
    repo.edit(TABLE, |text| text.replacen("];", "    (0x2001, Entry::InvalidFlags, Entry::InvalidFlags),\n];", 1));
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 2] = [edited_value, unmeasured_row];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "nls-table",
    kind: crate::Kind::Ledger,
    about: "地域の情報の表 (nls_table.rs) は guest/lcdump.golden の測った値の写しで、手で直した値も測っていない種類も無い",
    check: nls_table,
    breaks: &BREAKS,
};
