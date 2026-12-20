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

/// `prefix` で始まる `<prefix>CODE case=0x.. [キー] nocase=0x.. [キー]` の行の文字のコード (16 進の文字) と二つのキー
/// (`prefix` で始まらない行は None)。
fn char_line<'a>(line: &'a str, prefix: &str) -> Result<Option<(&'a str, Vec<u8>, Vec<u8>)>, String> {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let Some(rest) = line.strip_prefix(prefix) else { return Ok(None) };
    let words: Vec<&str> = rest.split(' ').collect();
    let [code, _, case, _, nocase] = words.as_slice() else { return Err(format!("語が 5 つでない: {line}")) };
    Ok(Some((code, hex(case)?, hex(nocase)?)))
}

/// guest/sortkey.golden から `SORT_WEIGHTS` (0x00 から 0x7F の重み、0x00 は測っていない) を作る。
pub fn generate(golden: &str) -> Result<String, String> {
    let mut entries: Vec<String> = vec!["Weight::Unmeasured".to_owned()];
    for line in golden.lines() {
        let Some((code, case, nocase)) = char_line(line, "char.0x")? else { continue };
        let code = usize::from_str_radix(code, 16).map_err(|error| format!("{line}: {error}"))?;
        if code != entries.len() {
            return Err(format!("文字の順に隙間か重なりがある: {line}"));
        }
        entries.push(entry(&case, &nocase).map_err(|error| format!("{line}: {error}"))?);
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

/// 日本語の 2 バイトの文字一つのキーを表の項目の式にする (guest/sortkeyja.ja-golden、808 の日本語の環境)。
///
/// 形は三つだけで、NORM_IGNORECASE でも同じキー:
/// - `WW WW 01 01 01 01 00`: 主の重みだけ (漢字)。
/// - `WW WW 01 01 03 01 01 00`: 主の重みと幅の重み 03 (全角の記号「」、)。
/// - `WW WW 01 [05] 01 01 [C4] FF 02 [C4] FF FF 01 00`: かな。区別の重み 05 は濁音、FF の前の C4 は小さいかな、02 の後の
///   C4 はカタカナ (無ければ清音・普通の大きさ・ひらがな)。
fn japanese_entry(case: &[u8], nocase: &[u8]) -> Result<String, String> {
    if case != nocase {
        return Err(format!("NORM_IGNORECASE でキーが変わる: {case:02x?} / {nocase:02x?}"));
    }
    match case {
        [a, b, 1, 1, 1, 1, 0] => return Ok(format!("Weight::Primary([{a:#04x}, {b:#04x}])")),
        [a, b, 1, 1, 3, 1, 1, 0] => return Ok(format!("Weight::Wide([{a:#04x}, {b:#04x}])")),
        _ => {}
    }
    let (Some(a), Some(b)) = (case.first(), case.get(1)) else { return Err(format!("主の重みが無い: {case:02x?}")) };
    let (voicing, at) = if case.get(2..6) == Some(&[1, 5, 1, 1][..]) {
        ("Voiced", 6)
    } else if case.get(2..5) == Some(&[1, 1, 1][..]) {
        ("Plain", 5)
    } else {
        return Err(format!("三つの形のどれでもないキー: {case:02x?}"));
    };
    let rest = case.get(at..).unwrap_or_default();
    let (size, rest) = if rest.first() == Some(&0xC4) { ("Small", rest.get(1..).unwrap_or_default()) } else { ("Normal", rest) };
    let script = if rest == [0xFF, 2, 0xC4, 0xFF, 0xFF, 1, 0] {
        "Katakana"
    } else if rest == [0xFF, 2, 0xFF, 0xFF, 1, 0] {
        "Hiragana"
    } else {
        return Err(format!("かなの余りの重みの形でない: {case:02x?}"));
    };
    Ok(format!("Weight::Kana(Kana {{ primary: [{a:#04x}, {b:#04x}], voicing: Voicing::{voicing}, size: KanaSize::{size}, script: Script::{script} }})"))
}

/// guest/sortkeyja.ja-golden から `JAPANESE_CHARS` (2 バイトの文字のコードの昇順の重み) を作る。1 バイトの文字の行 (`char.32`) は
/// ASCII の表 (guest/sortkey.golden) の文字で、sake の試験 (sortkeyja の guest) が同じキーになることを比べる。
pub fn japanese(golden: &str) -> Result<String, String> {
    let mut entries: Vec<(u16, String)> = Vec::new();
    for line in golden.lines() {
        let Some((code, case, nocase)) = char_line(line, "char.")? else { continue };
        if code.len() == 2 {
            continue;
        }
        if code.len() != 4 {
            return Err(format!("1 バイトでも 2 バイトでもない文字: {line}"));
        }
        let code = u16::from_str_radix(code, 16).map_err(|error| format!("{line}: {error}"))?;
        entries.push((code, japanese_entry(&case, &nocase).map_err(|error| format!("{line}: {error}"))?));
    }
    entries.sort_by_key(|(code, _)| *code);
    if entries.windows(2).any(|pair| pair.first().map(|(code, _)| code) == pair.get(1).map(|(code, _)| code)) {
        return Err("同じ文字の行が二つある".to_owned());
    }
    let mut out = String::new();
    writeln!(out, "/// guest/sortkeyja.ja-golden の 2 バイトの char.XXXX の行 (コードの昇順)。").map_err(|error| error.to_string())?;
    writeln!(out, "pub(super) static JAPANESE_CHARS: [(u16, Weight); {}] = [", entries.len()).map_err(|error| error.to_string())?;
    for (code, item) in entries {
        writeln!(out, "    ({code:#06x}, {item}),").map_err(|error| error.to_string())?;
    }
    out.push_str("];\n");
    Ok(out)
}
