//! ゲストの C (sake の kernelbase.dll、guest/crt/kernelbase.c) と互換層 (crates/sake/src/win/) が同じスレッド環境
//! (TEB) の欄の位置を使う約束。
//!
//! kernelbase.dll は最後のエラー・スレッドの番号・TLS・PeekMessageA の「列が空」の印を、互換層と同じスレッド環境の
//! 欄で読み書きする。C の `#define TEB_<名前> 0x..u` のどれにも、互換層に同じ名前の `const TEB_<名前>: u32 = 0x..;`
//! があり、値が同じでなければならない (片方だけ動かすと、互換層の書いた値をゲストが別の所で読む)。

use std::collections::BTreeMap;

use crate::{Repo, Report, Rule};

/// ゲストの C の kernelbase.dll。
const KERNELBASE_C: &str = "guest/crt/kernelbase.c";

/// `0x..` (u・_ を除く) の値。
fn hex(text: &str) -> Option<u32> {
    let digits: String = text.strip_prefix("0x")?.chars().filter(char::is_ascii_hexdigit).collect();
    u32::from_str_radix(&digits, 16).ok()
}

/// スレッド環境の欄の位置の名前か (32 ビットの TEB_ と、x64 の TEB64_)。
fn is_field(name: &str) -> bool {
    name.starts_with("TEB_") || name.starts_with("TEB64_")
}

/// C の `#define TEB_<名前> 0x..u` (x64 は TEB64_) の名前・値・行。
fn c_offsets(text: &str) -> Vec<(String, Option<u32>, usize)> {
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let mut words = line.split_whitespace();
        if words.next() != Some("#define") {
            continue;
        }
        let (Some(name), Some(value)) = (words.next(), words.next()) else { continue };
        if is_field(name) && value.starts_with("0x") {
            found.push((name.to_owned(), hex(value), index.saturating_add(1)));
        }
    }
    found
}

/// Rust の `const TEB_<名前>: u32 = 0x..;` (x64 は TEB64_) の名前から値。
fn rust_offsets(text: &str, into: &mut BTreeMap<String, u32>) {
    for line in text.lines() {
        let line = line.trim_start();
        let line = ["pub(crate) ", "pub(super) ", "pub "].iter().find_map(|scope| line.strip_prefix(scope)).unwrap_or(line);
        let Some((name, value)) = line.strip_prefix("const ").and_then(|rest| rest.split_once(": u32 = ")) else { continue };
        if !is_field(name) {
            continue;
        }
        if let Some(value) = hex(value.trim_end_matches(';')) {
            into.insert(name.to_owned(), value);
        }
    }
}

/// C の kernelbase.dll のスレッド環境の欄の位置は、互換層の同じ名前の位置と同じ。
pub fn teb_offsets(repo: &Repo, report: &mut Report) {
    let mut rust = BTreeMap::new();
    for (_, text) in repo.under("crates/sake/src/win/", ".rs") {
        rust_offsets(text, &mut rust);
    }
    let offsets = c_offsets(repo.text(KERNELBASE_C));
    if offsets.is_empty() {
        report.add(KERNELBASE_C, 1, "スレッド環境の欄の位置 (#define TEB_<名前> 0x..u) が一つも無い (読み方が変わった)");
    }
    for (name, value, line) in offsets {
        match (value, rust.get(&name)) {
            (Some(value), Some(&expected)) if value == expected => {}
            (Some(value), Some(&expected)) => report.add(KERNELBASE_C, line, format!("{name} が 0x{value:X} だが、互換層の {name} は 0x{expected:X} (同じ欄を読み書きしない)")),
            (_, None) => report.add(KERNELBASE_C, line, format!("{name} と同じ名前の欄の位置 (const {name}: u32) が crates/sake/src/win/ に無い (互換層の位置と照らせない)")),
            (None, Some(_)) => report.add(KERNELBASE_C, line, format!("{name} の値が 16 進の数として読めない")),
        }
    }
}

/// 自己試験: C の印の位置を一語ずらす。
pub(crate) fn shifted_in_c(repo: &mut Repo) {
    repo.edit(KERNELBASE_C, |text| text.replacen("#define TEB_PEEK_EMPTY 0xACu", "#define TEB_PEEK_EMPTY 0xB0u", 1));
}

/// 自己試験: 互換層の最後のエラーの位置を動かす。
pub(crate) fn moved_in_rust(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/teb.rs", |text| text.replacen("const TEB_LAST_ERROR: u32 = 0x34;", "const TEB_LAST_ERROR: u32 = 0x38;", 1));
}

/// 自己試験: C だけに欄の位置を足す。
pub(crate) fn only_in_c(repo: &mut Repo) {
    repo.edit(KERNELBASE_C, |text| text.replacen("#define TEB_PEEK_EMPTY 0xACu", "#define TEB_PEEK_EMPTY 0xACu\n#define TEB_STACK_GUARD 0x78u", 1));
}

/// 自己試験: x64 の側だけ、TLS の欄の位置をずらす。
pub(crate) fn shifted_wide(repo: &mut Repo) {
    repo.edit(KERNELBASE_C, |text| text.replacen("#define TEB64_TLS_SLOTS 0x1480u", "#define TEB64_TLS_SLOTS 0x1488u", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "teb-offsets",
    kind: crate::Kind::Structure,
    about: "ゲストの C の kernelbase.dll (guest/crt/kernelbase.c) のスレッド環境の欄の位置 (#define TEB_<名前>、x64 は TEB64_<名前>) は、互換層の同じ名前の位置 (const の u32) と同じ (互換層とゲストが同じ欄を読み書きする)",
    check: teb_offsets,
    breaks: &[shifted_in_c, moved_in_rust, only_in_c, shifted_wide],
};
