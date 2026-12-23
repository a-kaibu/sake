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

/// C の `#define TEB_<名前> 0x..u` の名前・値・行。
fn c_offsets(text: &str) -> Vec<(String, Option<u32>, usize)> {
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let mut words = line.split_whitespace();
        if words.next() != Some("#define") {
            continue;
        }
        let (Some(name), Some(value)) = (words.next(), words.next()) else { continue };
        if name.starts_with("TEB_") && value.starts_with("0x") {
            found.push((name.to_owned(), hex(value), index.saturating_add(1)));
        }
    }
    found
}

/// Rust の `const TEB_<名前>: u32 = 0x..;` の名前から値。
fn rust_offsets(text: &str, into: &mut BTreeMap<String, u32>) {
    for line in text.lines() {
        let line = line.trim_start();
        let line = line.strip_prefix("pub(crate) ").or_else(|| line.strip_prefix("pub(super) ")).or_else(|| line.strip_prefix("pub ")).unwrap_or(line);
        let Some(rest) = line.strip_prefix("const TEB_") else { continue };
        let Some((name, value)) = rest.split_once(": u32 = ") else { continue };
        if let Some(value) = hex(value.trim_end_matches(';')) {
            into.insert(format!("TEB_{name}"), value);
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

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "teb-offsets",
    kind: crate::Kind::Structure,
    about: "ゲストの C の kernelbase.dll (guest/crt/kernelbase.c) のスレッド環境の欄の位置 (#define TEB_<名前>) は、互換層の同じ名前の位置 (const TEB_<名前>: u32) と同じ (互換層とゲストが同じ欄を読み書きする)",
    check: teb_offsets,
    breaks: &[shifted_in_c, moved_in_rust, only_in_c],
};
