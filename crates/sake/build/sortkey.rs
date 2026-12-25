//! Windows 実機で測った ASCII の文字の並べ方の重み (guest/sortkey.golden) から、sake の表 (`OUT_DIR/sortkey_table.rs`) を作る。
//!
//! guest/sortkey.golden の行 (書き方は guest/sortkey.c):
//! - `char.0x000000NN case=0x.. [キー] nocase=0x.. [キー]`: 一文字 NN (0x01 から 0x7F) の LCMAP_SORTKEY のキー。
//!   形は三つだけ: `WW WW 01 01 01 01 00` (主の重み WW WW)、`WW WW 01 01 12 01 01 00` (主の重みと大文字の印、
//!   NORM_IGNORECASE では前の形)、`01 01 01 01 FF FF SS SS 00` (主の重みを持たず、特別の重み SS SS を持つ)。
//! - `text.[..]`: 組み合わせた文字列のキー (表には使わない。sake の実装が組み立てるキーを guest の試験が比べる)。
//!
//! 表は実機の出力だけから作る。0x01 から 0x7F の行が欠けるか、三つの形のどれでもなければ、ビルドを失敗させる。

use sake_tablegen::Lines;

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
    out.item("guest/sortkey.golden の char.0x.. の行 (ASCII の文字ごとの重み)。", format_args!("pub(super) static SORT_WEIGHTS: [Weight; 128] = ["));
    for item in entries {
        out.line(format_args!("    {item},"));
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
    out.item("guest/sortkeyja.ja-golden の 2 バイトの char.XXXX の行 (コードの昇順)。", format_args!("pub(super) static JAPANESE_CHARS: [(u16, Weight); {}] = [", entries.len()));
    for (code, item) in entries {
        out.line(format_args!("    ({code:#06x}, {item}),"));
    }
    out.push_str("];\n");
    Ok(out)
}

/// guest/lonebyte.ja-golden の `byte 0x000000NN .. key= 0x.. 0x..` の行から、932 の一つだけのバイト 0x80 から 0xFF のキー
/// `LONE_KEYS` を作る。行が欠けるか、キーが 00 で終わらなければビルドを失敗させる。
pub fn lone(golden: &str) -> Result<String, String> {
    let mut entries: Vec<Vec<u8>> = Vec::new();
    for line in golden.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let Some(rest) = line.strip_prefix("byte ") else { continue };
        let (code, rest) = rest.split_once(' ').ok_or_else(|| format!("バイトの後が無い: {line}"))?;
        if usize::try_from(number(code)?) != Ok(entries.len().saturating_add(0x80)) {
            return Err(format!("バイトの順に隙間か重なりがある: {line}"));
        }
        let (_, key) = rest.split_once(" key= ").ok_or_else(|| format!("キーが無い: {line}"))?;
        let key: Vec<u8> = key.split(' ').map(|word| number(word).and_then(|value| u8::try_from(value).map_err(|error| format!("{word}: {error}")))).collect::<Result<_, _>>()?;
        if key.last() != Some(&0) {
            return Err(format!("00 で終わらないキー: {line}"));
        }
        entries.push(key);
    }
    if entries.len() != 0x80 {
        return Err(format!("0x80 から 0xFF の行が揃っていない ({} 行)", entries.len()));
    }
    let mut out = String::new();
    out.item("guest/lonebyte.ja-golden の byte の行 (932 の一つだけのバイト 0x80 からの LCMAP_SORTKEY のキー)。", format_args!("pub(super) static LONE_KEYS: [&[u8]; 128] = ["));
    for key in entries {
        out.line(format_args!("    &{key:#04x?},"));
    }
    out.push_str("];\n");
    Ok(out)
}

/// 932 の ASCII でない文字の数 (1 バイトの 0x80・0xA0-0xDF・0xFD-0xFF と、先頭 0x81-0x9F・0xE0-0xFC × 後 0x40-0x7E・0x80-0xFC)。
const CODES_932: usize = 68 + 60 * 188;

/// 932 の ASCII でない文字の、guest/sortkey932.c が問う順の番号 (問わない値は `None`)。ゲストと同じ順に数える:
/// 1 バイトの文字を小さい順に、続けて先頭のバイトの順・後のバイトの順に。
pub fn ordinal_932(code: u16) -> Option<u16> {
    let mut codes: Vec<u16> = Vec::new();
    for byte in 0x80..=0xFFu16 {
        if !lead_932(byte) {
            codes.push(byte);
        }
    }
    for lead in 0x81..=0xFCu16 {
        if !lead_932(lead) {
            continue;
        }
        for trail in 0x40..=0xFCu16 {
            if trail != 0x7F {
                codes.push((lead << 8) | trail);
            }
        }
    }
    codes.iter().position(|&known| known == code).and_then(|at| u16::try_from(at).ok())
}

/// 932 の先頭のバイトか。
const fn lead_932(byte: u16) -> bool {
    matches!(byte, 0x81..=0x9F | 0xE0..=0xFC)
}

/// `0x` のついた (または `single()` の書いた 0x の無い) 16 進の数。
fn number(text: &str) -> Result<u32, String> {
    u32::from_str_radix(text.strip_prefix("0x").unwrap_or(text), 16).map_err(|error| format!("{text}: {error}"))
}

/// `name` で始まる語の残り。
fn field<'a>(word: &'a str, name: &str, line: &str) -> Result<&'a str, String> {
    word.strip_prefix(name).ok_or_else(|| format!("{name} が無い: {line}"))
}

/// 16 進のバイト列 (括弧なし、空もある)。
fn bare_hex(text: &str) -> Result<Vec<u8>, String> {
    hex(&format!("[{text}]"))
}

/// guest/sortkey932.txt (808 の日本語の Windows で guest/sortkey932.c を動かした標準出力) から、932 の ASCII でない文字の
/// 主の重みの並び `PRIMARY_RUNS_932`、前の文字で主の重みが変わる文字 `CONTEXT_932`、lstrcmpiA の確かめの答え
/// `PAIR_ORDERS_932` を作る。run の行が全ての文字を問う順に隙間なく覆わないか、主の重みに 00 か 01 があればビルドを失敗させる。
pub fn generate_932(output: &str) -> Result<String, String> {
    let mut runs = String::new();
    let mut run_count = 0usize;
    let mut next = 0usize;
    let mut context: Vec<u32> = Vec::new();
    let mut pairs: Vec<&str> = Vec::new();
    for line in output.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let words: Vec<&str> = line.split(' ').collect();
        match words.as_slice() {
            ["run", code, count, prim, step] => {
                let code = number(field(code, "code=", line)?)?;
                let count = number(field(count, "count=", line)?)?;
                let prim = bare_hex(field(prim, "prim=", line)?)?;
                let step = number(field(step, "step=", line)?)?;
                let ordinal = u16::try_from(code).ok().and_then(ordinal_932).ok_or_else(|| format!("問わない文字: {line}"))?;
                if usize::from(ordinal) != next {
                    return Err(format!("文字の順に隙間か重なりがある: {line}"));
                }
                if prim.iter().any(|&byte| byte < 2) {
                    return Err(format!("主の重みに 00 か 01 がある: {line}"));
                }
                if count == 0 || (count > 1 && !(1..=4).contains(&prim.len())) {
                    return Err(format!("並びの形が問う書き方と違う: {line}"));
                }
                runs.line(format_args!("    PrimaryRun {{ start: {ordinal}, count: {count}, first: &{prim:#04x?}, step: {step:#x} }},"));
                run_count = run_count.checked_add(1).ok_or("run の行が多すぎる")?;
                next = next.checked_add(usize::try_from(count).map_err(|error| error.to_string())?).ok_or("文字の数が多すぎる")?;
            }
            ["ctx", code, _, _] => {
                let code = number(code.strip_prefix("code=").ok_or_else(|| format!("code= が無い: {line}"))?)?;
                if !context.contains(&code) {
                    context.push(code);
                }
            }
            [pair, order] if pair.starts_with("pair.") => pairs.push(order.strip_prefix("order=").ok_or_else(|| format!("order= が無い: {line}"))?),
            ["sortkey932:", _] => {}
            _ => return Err(format!("知らない行: {line}")),
        }
    }
    if next != CODES_932 {
        return Err(format!("run の行が全ての文字を覆わない ({next} / {CODES_932})"));
    }
    let mut out = String::new();
    out.item("guest/sortkey932.txt の run の行 (932 の ASCII でない文字の主の重みの並び。start は問う順の番号)。", format_args!("pub(super) static PRIMARY_RUNS_932: [PrimaryRun; {run_count}] = ["));
    out.push_str(&runs);
    out.push_str("];\n");
    out.item("guest/sortkey932.txt の ctx の行 (前の文字で主の重みが変わる文字)。", format_args!("pub(super) static CONTEXT_932: [u16; {}] = {context:#06x?};", context.len()));
    let orders: Vec<&str> = pairs
        .iter()
        .map(|order| match *order {
            "less" => Ok("Ordering::Less"),
            "greater" => Ok("Ordering::Greater"),
            "equal" => Ok("Ordering::Equal"),
            other => Err(format!("知らない順: {other}")),
        })
        .collect::<Result<_, _>>()?;
    out.item("guest/sortkey932.txt の pair の行 (guest/sortkey932.c の組の lstrcmpiA の答え)。", format_args!("#[cfg(test)]\npub(super) static PAIR_ORDERS_932: [Ordering; {}] = [{}];", orders.len(), orders.join(", ")));
    Ok(out)
}
