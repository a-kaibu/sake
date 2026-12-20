//! Windows 実機で測った OEM と ANSI のバイトの写し (guest/oemchar.golden) から、sake の表 (`OUT_DIR/oem_table.rs`) を作る。
//!
//! 表の形は crates/sake/src/win/user32/bytemap.rs と同じ。CI の Windows は OEM が 437、ANSI が 1252 なので、表は
//! 437 と 1252 の間の写し。
//!
//! guest/oemchar.golden の行 (書き方は guest/oemchar.c):
//! - oem.0xRRRRRRR0: w w w w・char.0xRRRRRRR0: w w w w: OemToCharA・CharToOemA で 16 バイト (0xR0 から) を一つずつ写した
//!   結果 (32 ビットの語に 4 バイトずつ、小さい方のバイトが先)。行は 0x00 から 0xF0 まで 16 行、隙間も重なりも無い。
//!   0x00 は写さず 0 を書いた。
//! - oembuff.・charbuff.・oem.same などの答えの行: 関数の約束 (表には使わない。sake の実装と試験が比べる)。
//!
//! 表は実機の出力だけから作る。行が欠けたり形が違ったりすれば、ビルドを失敗させる。

use std::fmt::Write as _;

/// `0x` で始まる 16 進の 32 ビット。
pub fn word(text: &str) -> Result<u32, String> {
    let digits = text.strip_prefix("0x").ok_or_else(|| format!("0x で始まらない: {text}"))?;
    u32::from_str_radix(digits, 16).map_err(|error| format!("{text}: {error}"))
}

/// `prefix` の 16 行を 256 バイトの表にする。
fn table(golden: &str, prefix: &str) -> Result<[u8; 256], String> {
    let mut found: Vec<u8> = Vec::with_capacity(256);
    for line in golden.lines() {
        let Some(rest) = line.strip_prefix(prefix) else { continue };
        let Some((start, words)) = rest.split_once(": ") else { continue };
        if !start.starts_with("0x") {
            continue;
        }
        if usize::try_from(word(start)?).ok() != Some(found.len()) {
            return Err(format!("行の順に隙間か重なりがある: {line}"));
        }
        let words: Vec<&str> = words.split(' ').collect();
        if words.len() != 4 {
            return Err(format!("語が 4 つでない: {line}"));
        }
        for text in words {
            found.extend(word(text)?.to_le_bytes());
        }
    }
    let found: [u8; 256] = found.try_into().map_err(|rows: Vec<u8>| format!("{prefix} の表が 256 バイトでない ({})", rows.len()))?;
    if found[0] != 0 {
        return Err(format!("{prefix} の 0x00 が 0 でない"));
    }
    Ok(found)
}

/// guest/oemchar.golden から `OEM_TO_CHAR` (OemToCharA) と `CHAR_TO_OEM` (CharToOemA) を作る。
pub fn generate(golden: &str) -> Result<String, String> {
    let mut out = String::new();
    for (name, prefix) in [("OEM_TO_CHAR", "oem."), ("CHAR_TO_OEM", "char.")] {
        let found = table(golden, prefix)?;
        writeln!(out, "/// guest/oemchar.golden の {prefix}0x.. の行 (バイトごとの写し)。").map_err(|error| error.to_string())?;
        write!(out, "pub(super) static {name}: [u8; 256] = [").map_err(|error| error.to_string())?;
        for byte in found {
            write!(out, "{byte:#04x},").map_err(|error| error.to_string())?;
        }
        out.push_str("];\n");
    }
    Ok(out)
}
