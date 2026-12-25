//! 規則 `guest-text`: ゲストの UTF-16 の文字列は sake::text の型 (`Wide`・`Wtf8`) で持ち、`String` へ変えて壊す道を
//! 開けない (こた 2026-12-21「W版のAPIを増やすときに、Stringへ変換して壊れる道を型で塞いでおく」)。
//!
//! W 版の関数の文字列は対になっていないサロゲートも正しい値で、NTFS は名前をその並びのまま持つ (guest/lonename.golden)。
//! 型が守ること: `Wide` は単位の並びのまま、`Wtf8` はサロゲートも損なわない WTF-8 で、どちらも `String` を作らない
//! (`Wtf8::as_str` はサロゲートを含めば `None`)。記憶域の道筋 `HostPath` と一覧の名前 `Listed::name` は `Wtf8` を持つ。
//! `String::from_utf16`・`from_utf16_lossy`・`char::decode_utf16` は clippy.toml が禁じる (clippy-disallowed)。
//!
//! この規則はその型を緩める変更を止める:
//! - sake::text の型に `String` を返す関数・`Display`・`String` への変換を足すこと。
//! - `HostPath` の部分と `Listed::name` を `String` に戻すこと。
//! - UTF-16 の単位を一つずつ文字にする `char::from_u32(u32::from(..))` (対を壊し、サロゲートを捨てる) を書くこと
//!   (`char::from_u32` は他の正しい使い方があるので clippy では禁じられない)。

use crate::{Repo, Report, Rule};

/// ゲストの文字列の型。
const TEXT_RS: &str = "crates/sake/src/text.rs";
/// ホストとの境界の型。
const HOST_RS: &str = "crates/sake/src/host/mod.rs";

/// 型の宣言に無ければならない行と、無いときの理由。
const DECLARED: [(&str, &str, &str); 4] = [
    (TEXT_RS, "pub struct Wide(Vec<u16>);", "ゲストの文字列 Wide が UTF-16 の単位の並びを持っていない"),
    (TEXT_RS, "pub struct Wtf8(Vec<u8>);", "ホストへ渡す名前 Wtf8 が WTF-8 のバイトを持っていない"),
    (HOST_RS, "pub struct HostPath(Vec<Wtf8>);", "記憶域の道筋の部分が Wtf8 でない (String は対になっていないサロゲートを持てない)"),
    (HOST_RS, "    pub name: Wtf8,", "一覧の名前 Listed::name が Wtf8 でない (String は対になっていないサロゲートを持てない)"),
];

/// sake::text に書いてはならない形 (String を作る道) と理由。
const NO_STRING: [(&str, &str); 4] = [
    ("-> String", "sake::text が String を返す関数を持つ: Wtf8::as_str (サロゲートを含めば None) を使う"),
    ("for String", "sake::text の型から String への変換を足している"),
    ("impl fmt::Display", "sake::text の型が Display を持つ (to_string で String になる)"),
    ("impl std::fmt::Display", "sake::text の型が Display を持つ (to_string で String になる)"),
];

/// UTF-16 の単位を一つずつ文字にする書き方。
const UNIT_TO_CHAR: &str = "char::from_u32(u32::from(";

/// Rust のソースを見る場所。
const SOURCES: [&str; 3] = ["crates/", "checks/", "fuzz/"];

/// 型が誤りを止め、型を緩める変更が無い。
pub(crate) fn guest_text(repo: &Repo, report: &mut Report) {
    for (path, needle, why) in DECLARED {
        if !repo.text(path).lines().any(|line| line == needle) {
            report.add(path, 1, why);
        }
    }
    for (at, line) in repo.text(TEXT_RS).lines().enumerate() {
        let code = line.trim_start();
        if code.starts_with("//") {
            continue;
        }
        for (needle, why) in NO_STRING {
            if code.contains(needle) {
                report.add(TEXT_RS, at.saturating_add(1), why);
            }
        }
    }
    for prefix in SOURCES {
        for (path, text) in repo.under(prefix, ".rs") {
            if path.starts_with("crates/sake-lint/") {
                continue;
            }
            for (at, line) in text.lines().enumerate() {
                if !line.trim_start().starts_with("//") && line.contains(UNIT_TO_CHAR) {
                    report.add(path, at.saturating_add(1), "UTF-16 の単位を一つずつ文字にしている (対を壊し、サロゲートを捨てる): sake::text::Wtf8::code_points か ASCII の u8 を使う");
                }
            }
        }
    }
}

/// 規則と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "guest-text",
    kind: crate::Kind::Structure,
    about: "ゲストの UTF-16 の文字列は sake::text の Wide (単位の並び) と Wtf8 (ホストへ渡す WTF-8) で持ち、String を作る道を足さず、HostPath と Listed::name は Wtf8 で、UTF-16 の単位を一つずつ char にしない",
    check: guest_text,
    breaks: &[
        |repo| repo.edit(HOST_RS, |text| text.replace("pub struct HostPath(Vec<Wtf8>);", "pub struct HostPath(Vec<String>);")),
        |repo| repo.edit(HOST_RS, |text| text.replace("    pub name: Wtf8,", "    pub name: String,")),
        |repo| repo.edit(TEXT_RS, |text| text.replace("pub struct Wide(Vec<u16>);", "pub struct Wide(String);")),
        |repo| repo.append(TEXT_RS, "impl Wide {\n    pub fn lossy(&self) -> String {\n        String::new()\n    }\n}\n"),
        |repo| repo.append(TEXT_RS, "impl fmt::Display for Wtf8 {\n    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {\n        f.write_str(\"\")\n    }\n}\n"),
        |repo| repo.append(TEXT_RS, "impl From<Wide> for String {\n    fn from(_: Wide) -> Self {\n        Self::new()\n    }\n}\n"),
        |repo| repo.append("crates/sake/src/win/kernel32/library.rs", "fn unit_text(units: &[u16]) -> Vec<char> { units.iter().filter_map(|unit| char::from_u32(u32::from(*unit))).collect() }\n"),
        |repo| repo.append("crates/sake/tests/path.rs", "fn unit_text(unit: u16) -> Option<char> { char::from_u32(u32::from(unit)) }\n"),
    ],
};
