//! Windows 実機で書き出した CP932 の変換 (guest/cp932.golden) の、変換できる符号の読み方。

use std::collections::BTreeMap;

/// 変換できる符号 (1 バイトか、先頭のバイト × 256 + 続きのバイト) と、その UTF-16。
///
/// 読む行は `single.XX` (1 バイトの変換を 16 個ずつ) と `dbcs.LL` (先頭のバイト LL と続きのバイト 00..FF の変換)。どちらも、文字でない符号は
/// `lead` か `----`。
pub fn decoded(golden: &str) -> Result<BTreeMap<u16, u16>, String> {
    let mut out = BTreeMap::new();
    for line in golden.lines() {
        let Some((name, cells)) = line.split_once('=') else { continue };
        let Some((kind, row)) = name.split_once('.') else { continue };
        let (high, count) = match (kind, u8::from_str_radix(row, 16)) {
            ("single", Ok(first)) => (u16::from(first), 16),
            ("dbcs", Ok(lead)) => (u16::from_be_bytes([lead, 0]), 256),
            _ => continue,
        };
        let cells: Vec<&str> = cells.split(' ').collect();
        if cells.len() != count {
            return Err(format!("{name}: {count} 個でない"));
        }
        for (code, cell) in (high..=u16::MAX).zip(cells) {
            if !matches!(cell, "lead" | "----") {
                out.insert(code, u16::from_str_radix(cell, 16).map_err(|error| format!("{name}: {cell}: {error}"))?);
            }
        }
    }
    if out.is_empty() { Err("変換の行が無い".to_owned()) } else { Ok(out) }
}
