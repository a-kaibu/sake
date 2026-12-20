//! Windows 実機で測った ASCII の文字の並べ方の重み (guest/sortkey.golden) から、sake の表 (`OUT_DIR/sortkey_table.rs`) を作る。
//!
//! guest/sortkey.golden の行 (書き方は guest/sortkey.c):
//! - `char.0x000000NN case=0x.. [キー] nocase=0x.. [キー]`: 一文字 NN (0x01 から 0x7F) の LCMAP_SORTKEY のキー。
//!   形は三つだけ: `WW WW 01 01 01 01 00` (主の重み WW WW)、`WW WW 01 01 12 01 01 00` (主の重みと大文字の印、
//!   NORM_IGNORECASE では前の形)、`01 01 01 01 FF FF SS SS 00` (主の重みを持たず、特別の重み SS SS を持つ)。
//! - `text.[..]`: 組み合わせた文字列のキー (表には使わない。sake の実装が組み立てるキーを guest の試験が比べる)。
//!
//! 表は実機の出力だけから作る。0x01 から 0x7F の行が欠けるか、三つの形のどれでもなければ、ビルドを失敗させる。

use std::fmt::Write as _;

/// 一文字のキーを表の項目の式にする。
fn entry(case: &[u8], nocase: &[u8]) -> Result<String, String> {
    match (case, nocase) {
        ([a, b, 1, 1, 1, 1, 0], [c, d, 1, 1, 1, 1, 0]) if (a, b) == (c, d) => Ok(format!("Weight::Primary([{a:#04x}, {b:#04x}])")),
        ([a, b, 1, 1, 0x12, 1, 1, 0], [c, d, 1, 1, 1, 1, 0]) if (a, b) == (c, d) => Ok(format!("Weight::Upper([{a:#04x}, {b:#04x}])")),
        ([1, 1, 1, 1, 0xFF, 0xFF, a, b, 0], _) if case == nocase => Ok(format!("Weight::Special([{a:#04x}, {b:#04x}])")),
        _ => Err(format!("三つの形のどれでもないキー: {case:02x?} / {nocase:02x?}")),
    }
}

/// `[..]` の中の 16 進のバイト列。
fn hex(text: &str) -> Result<Vec<u8>, String> {
    let inner = text.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')).ok_or_else(|| format!("[..] でない: {text}"))?;
    (0..inner.len()).step_by(2).map(|at| inner.get(at..at.saturating_add(2)).ok_or_else(|| format!("奇数の桁: {text}")).and_then(|pair| u8::from_str_radix(pair, 16).map_err(|error| format!("{text}: {error}")))).collect()
}

/// guest/sortkey.golden から `SORT_WEIGHTS` (0x00 から 0x7F の重み、0x00 は測っていない) を作る。
pub fn generate(golden: &str) -> Result<String, String> {
    let mut entries: Vec<String> = vec!["Weight::Unmeasured".to_owned()];
    for line in golden.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let Some(rest) = line.strip_prefix("char.0x") else { continue };
        let words: Vec<&str> = rest.split(' ').collect();
        let [code, _, case, _, nocase] = words.as_slice() else { return Err(format!("語が 5 つでない: {line}")) };
        let code = usize::from_str_radix(code, 16).map_err(|error| format!("{line}: {error}"))?;
        if code != entries.len() {
            return Err(format!("文字の順に隙間か重なりがある: {line}"));
        }
        entries.push(entry(&hex(case)?, &hex(nocase)?).map_err(|error| format!("{line}: {error}"))?);
    }
    if entries.len() != 0x80 {
        return Err(format!("0x01 から 0x7F の行が揃っていない ({} 行)", entries.len().saturating_sub(1)));
    }
    let mut out = String::new();
    writeln!(out, "/// guest/sortkey.golden の char.0x.. の行 (ASCII の文字ごとの重み)。").map_err(|error| error.to_string())?;
    writeln!(out, "pub(super) static SORT_WEIGHTS: [Weight; 128] = [").map_err(|error| error.to_string())?;
    for item in entries {
        writeln!(out, "    {item},").map_err(|error| error.to_string())?;
    }
    out.push_str("];\n");
    Ok(out)
}
