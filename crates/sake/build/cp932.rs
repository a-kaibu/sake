//! Windows 実機で書き出した CP932 の変換の全体 (guest/cp932.golden) から、sake の変換の表を作る。
//!
//! 表は実機の出力だけから作り、推測で埋めない。出力が表の形 (一つの先頭のバイトの組の結果、
//! 変換できないものの扱い) に収まらなければ、ビルドを失敗させる。表の形は
//! crates/sake/src/win/kernel32/codepage/cp932.rs の型 (`Single`・`Pair`・`Loose`・`Encoded`) と同じ。
//!
//! 読む行 (書き方は guest/cp932.c):
//! - single.XX: 先頭のバイトでない 1 バイトの変換 (16 個ずつ、`lead` か `----` か UTF-16)。
//! - single.loose: 変換できない 1 バイトの、フラグ無しの変換。
//! - dbcs.LL: 先頭のバイト LL と続きのバイト 00..FF の変換 (`----` は変換できない)。
//! - loose.LL: 変換できない組の、フラグ無しの変換 (続きのバイト:UTF-16 の列)。
//! - alone.LL: 先頭のバイトだけの列の、フラグ付き (e エラーコード) とフラグ無しの変換。
//! - enc.UUUU: 表を逆に引いた結果と違う WideCharToMultiByte の結果 (既定と WC_NO_BEST_FIT_CHARS)。

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// 変換できない列に MB_ERR_INVALID_CHARS が返すエラー (ERROR_NO_UNICODE_TRANSLATION)。
const NO_UNICODE_TRANSLATION: &str = "e0459";

/// 1 バイトの読み方。
#[derive(Clone, Copy)]
enum Single {
    Char(u16),
    Lead,
    Invalid,
}

/// 変換できない組のフラグ無しの結果。
#[derive(Clone, Copy)]
enum Loose {
    /// 2 バイトを一文字にする。
    Both(u16),
    /// 先頭のバイトだけを一文字にし、続きのバイトから読み直す。
    LeadOnly(u16),
}

/// 組の読み方。
#[derive(Clone, Copy)]
enum Pair {
    Char(u16),
    Invalid(Loose),
}

/// WideCharToMultiByte の一文字の結果。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Encoded {
    One(u8),
    Two(u8, u8),
    Default,
}

fn hex16(text: &str) -> Result<u16, String> {
    if text.len() != 4 {
        return Err(format!("4 桁の 16 進でない: {text}"));
    }
    u16::from_str_radix(text, 16).map_err(|error| format!("{text}: {error}"))
}

fn hex8(text: &str) -> Result<u8, String> {
    if text.len() != 2 {
        return Err(format!("2 桁の 16 進でない: {text}"));
    }
    u8::from_str_radix(text, 16).map_err(|error| format!("{text}: {error}"))
}

/// UTF-16 の列 (`,` 区切り)。エラー (`e....`) なら `None`。
fn units(text: &str) -> Result<Option<Vec<u16>>, String> {
    if text.starts_with('e') {
        return Ok(None);
    }
    text.split(',').map(hex16).collect::<Result<Vec<_>, _>>().map(Some)
}

/// `name=` で始まる行の残り。
fn field<'a>(lines: &BTreeMap<&'a str, &'a str>, name: &str) -> Result<&'a str, String> {
    lines.get(name).copied().ok_or_else(|| format!("{name} の行が無い"))
}

/// 読んだ表。
struct Table {
    single: [Single; 256],
    single_loose: BTreeMap<u8, u16>,
    /// 先頭のバイトの順に、その組の 256 個。
    pairs: Vec<(u8, [Pair; 256])>,
    alone_loose: Vec<u16>,
    encode: Vec<(u16, Encoded, Encoded)>,
    /// MB_COMPOSITE で二つに分かれる文字 (UTF-16 の順)。
    composite: Vec<(u16, [u16; 2])>,
}

fn read_singles(lines: &BTreeMap<&str, &str>) -> Result<[Single; 256], String> {
    let mut single = [Single::Invalid; 256];
    for row in 0..16u8 {
        let name = format!("single.{:02x}", row.wrapping_mul(16));
        let cells: Vec<&str> = field(lines, &name)?.split(' ').collect();
        if cells.len() != 16 {
            return Err(format!("{name}: 16 個でない"));
        }
        for (column, cell) in cells.iter().enumerate() {
            let at = usize::from(row).wrapping_mul(16).wrapping_add(column);
            let slot = single.get_mut(at).ok_or("1 バイトの表の外")?;
            *slot = match *cell {
                "lead" => Single::Lead,
                "----" => Single::Invalid,
                unit => Single::Char(hex16(unit)?),
            };
        }
    }
    Ok(single)
}

/// `XX:列` の並び (先頭は空白)。
fn keyed(text: &str) -> Result<BTreeMap<u8, Vec<u16>>, String> {
    let mut out = BTreeMap::new();
    for cell in text.split(' ') {
        if cell.is_empty() {
            continue;
        }
        let (key, value) = cell.split_once(':').ok_or_else(|| format!("XX:列 でない: {cell}"))?;
        let value = units(value)?.ok_or_else(|| format!("フラグ無しの変換がエラーになった: {cell}"))?;
        out.insert(hex8(key)?, value);
    }
    Ok(out)
}

fn read(golden: &str) -> Result<Table, String> {
    let lines: BTreeMap<&str, &str> = golden.lines().filter_map(|line| line.split_once('=')).collect();
    let single = read_singles(&lines)?;
    let mut single_loose = BTreeMap::new();
    let loose_singles = keyed(field(&lines, "single.loose")?)?;
    for (byte, kind) in (0..=u8::MAX).zip(single) {
        let measured = loose_singles.get(&byte);
        match (kind, measured) {
            (Single::Invalid, Some(units)) => match units.as_slice() {
                [unit] => {
                    single_loose.insert(byte, *unit);
                }
                _ => return Err(format!("single.loose の {byte:02x} が一文字でない")),
            },
            (Single::Invalid, None) => return Err(format!("single.loose に {byte:02x} が無い")),
            (_, Some(_)) => return Err(format!("single.loose の {byte:02x} は変換できる 1 バイト")),
            (_, None) => {}
        }
    }
    // 先頭のバイトだけで終わる列。
    let mut alone_loose = Vec::new();
    let mut alone_by_lead = BTreeMap::new();
    for (lead, kind) in (0..=u8::MAX).zip(single) {
        if !matches!(kind, Single::Lead) {
            continue;
        }
        let alone = field(&lines, &format!("alone.{lead:02x}"))?;
        let (strict, loose) = alone.split_once(' ').ok_or_else(|| format!("alone.{lead:02x} の形"))?;
        if strict != NO_UNICODE_TRANSLATION {
            return Err(format!("alone.{lead:02x}: フラグ付きが {strict}"));
        }
        // 切れ端の型紙 (`Some([unit])`) と配列への `try_from` は Flux が扱えないので、長さと要素を別に見る。
        let list = units(loose)?.unwrap_or_default();
        let (1, Some(&unit)) = (list.len(), list.first()) else { return Err(format!("alone.{lead:02x}: フラグ無しが一文字でない")) };
        alone_loose.push(unit);
        alone_by_lead.insert(lead, unit);
    }
    // 続きのバイトを 1 バイトの列として読み直した結果 (組の 2 バイト目なので、先頭のバイトなら一つで終わる列)。
    let loose_one = |byte: u8| -> Result<u16, String> {
        match single.get(usize::from(byte)) {
            Some(Single::Char(unit)) => Ok(*unit),
            Some(Single::Invalid) => single_loose.get(&byte).copied().ok_or_else(|| format!("{byte:02x} のフラグ無しの変換が無い")),
            Some(Single::Lead) => alone_by_lead.get(&byte).copied().ok_or_else(|| format!("alone.{byte:02x} が無い")),
            None => Err("1 バイトの表の外".to_owned()),
        }
    };
    let mut pairs = Vec::new();
    for (lead, kind) in (0..=u8::MAX).zip(single) {
        if !matches!(kind, Single::Lead) {
            continue;
        }
        let name = format!("dbcs.{lead:02x}");
        let cells: Vec<&str> = field(&lines, &name)?.split(' ').collect();
        let loose = keyed(field(&lines, &format!("loose.{lead:02x}"))?)?;
        if cells.len() != 256 {
            return Err(format!("{name}: 256 個でない"));
        }
        let mut row = [Pair::Invalid(Loose::Both(0)); 256];
        for ((trail, cell), slot) in (0..=u8::MAX).zip(&cells).zip(row.iter_mut()) {
            *slot = match (*cell, loose.get(&trail)) {
                ("----", Some(result)) => match result.as_slice() {
                    [unit] => Pair::Invalid(Loose::Both(*unit)),
                    [unit, again] if *again == loose_one(trail)? => Pair::Invalid(Loose::LeadOnly(*unit)),
                    _ => return Err(format!("loose.{lead:02x} の {trail:02x}: 一文字でも、続きのバイトの読み直しでもない")),
                },
                ("----", None) => return Err(format!("loose.{lead:02x} に {trail:02x} が無い")),
                (_, Some(_)) => return Err(format!("loose.{lead:02x} の {trail:02x} は変換できる組")),
                (unit, None) => Pair::Char(hex16(unit)?),
            };
        }
        pairs.push((lead, row));
    }
    let encode = read_encode(golden, &single, &pairs)?;
    let composite = read_composite(golden, &single, &pairs)?;
    Ok(Table { single, single_loose, pairs, alone_loose, encode, composite })
}

/// `XXXX` (1 か 2 バイト)、続く `!` は既定の文字を使った印。
fn encoded(text: &str) -> Result<Encoded, String> {
    let (bytes, used) = match text.strip_suffix('!') {
        Some(bytes) => (bytes, true),
        None => (text, false),
    };
    match (bytes.len(), used) {
        (2, true) if bytes == "3f" => Ok(Encoded::Default),
        (_, true) => Err(format!("既定の文字を使ったのに '?' (3f) 一つでない: {text}")),
        (2, false) => Ok(Encoded::One(hex8(bytes)?)),
        (4, false) => Ok(Encoded::Two(hex8(bytes.get(..2).ok_or("短い")?)?, hex8(bytes.get(2..).ok_or("短い")?)?)),
        _ => Err(format!("1 か 2 バイトでない: {text}")),
    }
}

fn read_encode(golden: &str, single: &[Single; 256], pairs: &[(u8, [Pair; 256])]) -> Result<Vec<(u16, Encoded, Encoded)>, String> {
    // 表を逆に引く。最初に見つかったもの (1 バイト、続いて先頭のバイトと続きのバイトの順) を取るのは
    // ゲストの逆引きと同じ。
    let mut reverse: BTreeMap<u16, Encoded> = BTreeMap::new();
    for (byte, kind) in (0..=u8::MAX).zip(single) {
        if let Single::Char(unit) = kind {
            reverse.entry(*unit).or_insert(Encoded::One(byte));
        }
    }
    for (lead, row) in pairs {
        for (trail, pair) in (0..=u8::MAX).zip(row) {
            if let Pair::Char(unit) = pair {
                reverse.entry(*unit).or_insert(Encoded::Two(*lead, trail));
            }
        }
    }
    let mut table: BTreeMap<u16, (Encoded, Encoded)> = reverse.into_iter().map(|(unit, bytes)| (unit, (bytes, bytes))).collect();
    for line in golden.lines() {
        let Some(rest) = line.strip_prefix("enc.") else { continue };
        let (unit, results) = rest.split_once('=').ok_or_else(|| format!("enc の形: {line}"))?;
        let (best, strict) = results.split_once(' ').ok_or_else(|| format!("enc の形: {line}"))?;
        let (best, strict) = (encoded(best)?, encoded(strict)?);
        let unit = hex16(unit)?;
        if (best, strict) == (Encoded::Default, Encoded::Default) {
            // 表に無く、どちらも既定の文字なら、ゲストは書かない。表にある文字なら書く。
            table.remove(&unit);
            continue;
        }
        table.insert(unit, (best, strict));
    }
    Ok(table.into_iter().map(|(unit, (best, strict))| (unit, best, strict)).collect())
}

/// `flag.mb.<フラグ>.<列>=<文字>` の行: MB_COMPOSITE (0x2、0xa は MB_ERR_INVALID_CHARS 付き) だけが、
/// 変換できる文字を二つに分ける。他の受け付けるフラグ (0x1・0x4・0x9・0xc) はどの列も変えない。
fn read_composite(golden: &str, single: &[Single; 256], pairs: &[(u8, [Pair; 256])]) -> Result<Vec<(u16, [u16; 2])>, String> {
    let decoded = |code: &str| -> Result<u16, String> {
        let found = match code.len() {
            2 => match single.get(usize::from(hex8(code)?)) {
                Some(Single::Char(unit)) => Some(*unit),
                _ => None,
            },
            4 => {
                let (lead, trail) = (hex8(code.get(..2).ok_or("短い")?)?, hex8(code.get(2..).ok_or("短い")?)?);
                match pairs.iter().find(|(key, _)| *key == lead).and_then(|(_, row)| row.get(usize::from(trail))) {
                    Some(Pair::Char(unit)) => Some(*unit),
                    _ => None,
                }
            }
            _ => None,
        };
        found.ok_or_else(|| format!("flag.mb の {code} は変換できる列でない"))
    };
    let mut by_flag: BTreeMap<&str, BTreeMap<u16, [u16; 2]>> = BTreeMap::new();
    for line in golden.lines() {
        let Some(rest) = line.strip_prefix("flag.mb.") else { continue };
        let (key, result) = rest.split_once('=').ok_or_else(|| format!("flag.mb の形: {line}"))?;
        let (flag, code) = key.split_once('.').ok_or_else(|| format!("flag.mb の形: {line}"))?;
        if flag != "02" && flag != "0a" {
            return Err(format!("MB_COMPOSITE でないフラグが変換を変えた: {line}"));
        }
        let list = units(result)?.unwrap_or_default();
        let (2, Some(&first), Some(&second)) = (list.len(), list.first(), list.get(1)) else { return Err(format!("二つの文字に分かれていない: {line}")) };
        let parts = [first, second];
        by_flag.entry(flag).or_default().insert(decoded(code)?, parts);
    }
    let plain = by_flag.get("02").cloned().unwrap_or_default();
    if by_flag.get("0a").cloned().unwrap_or_default() != plain || plain.is_empty() {
        return Err("MB_COMPOSITE の分け方がフラグ 0x2 と 0xa で違うか、無い".to_owned());
    }
    Ok(plain.into_iter().collect())
}

fn single_source(single: Single, loose: Option<&u16>) -> Result<String, String> {
    Ok(match (single, loose) {
        (Single::Char(unit), _) => format!("Single::Char(0x{unit:04x})"),
        (Single::Lead, _) => "Single::Lead".to_owned(),
        (Single::Invalid, Some(unit)) => format!("Single::Invalid(0x{unit:04x})"),
        (Single::Invalid, None) => return Err("変換できない 1 バイトのフラグ無しの結果が無い".to_owned()),
    })
}

fn encoded_source(encoded: Encoded) -> String {
    match encoded {
        Encoded::One(byte) => format!("Encoded::One(0x{byte:02x})"),
        Encoded::Two(lead, trail) => format!("Encoded::Two(0x{lead:02x}, 0x{trail:02x})"),
        Encoded::Default => "Encoded::Default".to_owned(),
    }
}

/// 型の付いた小さな表を生成し、コンパイル時に元と同じ一枚の表に連結する。
fn write_encode(out: &mut String, rows: &[(u16, Encoded, Encoded)]) -> std::fmt::Result {
    let blocks = rows.chunks(256);
    for (index, block) in blocks.clone().enumerate() {
        writeln!(out, "\nstatic ENCODE_BLOCK_{index}: [(u16, Encoded, Encoded); {}] = [", block.len())?;
        for (unit, best, strict) in block {
            writeln!(out, "    (0x{unit:04x}, {}, {}),", encoded_source(*best), encoded_source(*strict))?;
        }
        out.push_str("];\n");
    }
    writeln!(out, "\n/// 表にある UTF-16 の一文字の、既定の変換と WC_NO_BEST_FIT_CHARS の変換 (UTF-16 の順)。")?;
    write!(out, "pub(super) static ENCODE: [(u16, Encoded, Encoded); {}] = ", rows.len())?;
    if rows.is_empty() {
        return writeln!(out, "[];");
    }
    writeln!(out, "{{\n    let mut rows = [(0, Encoded::Default, Encoded::Default); {}];", rows.len())?;
    out.push_str("    let remaining = rows.as_mut_slice();\n");
    let last = blocks.len().saturating_sub(1);
    for (index, block) in blocks.enumerate() {
        if index == last {
            writeln!(out, "    remaining.copy_from_slice(&ENCODE_BLOCK_{index});")?;
        } else {
            writeln!(out, "    assert!(remaining.len() >= {});", block.len())?;
            writeln!(out, "    let (prefix, remaining) = remaining.split_at_mut({});", block.len())?;
            writeln!(out, "    prefix.copy_from_slice(&ENCODE_BLOCK_{index});")?;
        }
    }
    out.push_str("    rows\n};\n");
    Ok(())
}

/// 表を Rust の文として書く。
fn source(table: &Table) -> Result<String, String> {
    let mut out = String::from("// guest/cp932.golden から crates/sake/build/cp932.rs が作った表。手で書き換えない。\n\n");
    let fail = |error: std::fmt::Error| error.to_string();
    out.push_str("/// 1 バイトの読み方。\npub(super) static SINGLE: [Single; 256] = [\n");
    for (byte, single) in (0..=u8::MAX).zip(table.single) {
        let text = match single {
            Single::Lead => format!("Single::Lead(&LEAD_{byte:02X})"),
            other @ (Single::Char(_) | Single::Invalid) => single_source(other, table.single_loose.get(&byte))?,
        };
        writeln!(out, "    {text},").map_err(fail)?;
    }
    out.push_str("];\n\n");
    for (byte, single) in (0..=u8::MAX).zip(table.single) {
        let not = if matches!(single, Single::Lead) { "" } else { "!" };
        writeln!(out, "const _: () = assert!({not}is_lead(0x{byte:02x}));").map_err(fail)?;
    }
    if table.pairs.len() != table.alone_loose.len() {
        return Err("先頭のバイトの数が alone と dbcs で違う".to_owned());
    }
    for ((lead, row), alone) in table.pairs.iter().zip(&table.alone_loose) {
        writeln!(out, "\nstatic LEAD_{lead:02X}: Lead = Lead {{\n    alone: 0x{alone:04x},\n    pairs: [").map_err(fail)?;
        for pair in row {
            let text = match pair {
                Pair::Char(unit) => format!("Pair::Char(0x{unit:04x})"),
                Pair::Invalid(Loose::Both(unit)) => format!("Pair::Invalid(Loose::Both(0x{unit:04x}))"),
                Pair::Invalid(Loose::LeadOnly(unit)) => format!("Pair::Invalid(Loose::LeadOnly(0x{unit:04x}))"),
            };
            writeln!(out, "        {text},").map_err(fail)?;
        }
        out.push_str("    ],\n};\n");
    }
    write_encode(&mut out, &table.encode).map_err(fail)?;
    writeln!(out, "\n/// MB_COMPOSITE で二つに分かれる文字 (UTF-16 の順)。\npub(super) static COMPOSITE: [(u16, [u16; 2]); {}] = [", table.composite.len()).map_err(fail)?;
    for (unit, [first, second]) in &table.composite {
        writeln!(out, "    (0x{unit:04x}, [0x{first:04x}, 0x{second:04x}]),").map_err(fail)?;
    }
    out.push_str("];\n");
    Ok(out)
}

/// 変換できる符号 (1 バイトか、先頭のバイト × 256 + 続きのバイト) と、その UTF-16。
pub fn decoded(golden: &str) -> Result<BTreeMap<u16, u16>, String> {
    let table = read(golden)?;
    let mut out = BTreeMap::new();
    for (byte, single) in (0..=u8::MAX).zip(table.single) {
        if let Single::Char(unit) = single {
            out.insert(u16::from(byte), unit);
        }
    }
    for (lead, row) in &table.pairs {
        for (trail, pair) in (0..=u8::MAX).zip(row) {
            if let Pair::Char(unit) = pair {
                out.insert(u16::from_be_bytes([*lead, trail]), *unit);
            }
        }
    }
    Ok(out)
}

/// guest/cp932.golden の内容から、表の Rust の文を作る。
pub fn generate(golden: &str) -> Result<String, String> {
    source(&read(golden)?)
}

/// `max=XXXXXXXX default=XXXX lead=<24 桁>` (max の桁は 1 か 8) を `PageInfo` の文にする。
fn page_info(text: &str) -> Result<String, String> {
    let mut max = None;
    let mut default = None;
    let mut lead = None;
    for part in text.split(' ') {
        match part.split_once('=') {
            Some(("max", value)) => max = Some(u32::from_str_radix(value, 16).map_err(|error| format!("{value}: {error}"))?),
            Some(("default", value)) if value.len() == 4 => default = Some([hex8(value.get(..2).ok_or("短い")?)?, hex8(value.get(2..).ok_or("短い")?)?]),
            Some(("lead", value)) if value.len() == 24 => {
                let bytes: Result<Vec<u8>, String> = (0..12usize).map(|i| hex8(value.get(i.saturating_mul(2)..i.saturating_mul(2).saturating_add(2)).ok_or("短い")?)).collect();
                lead = Some(bytes?);
            }
            _ => return Err(format!("CPINFO の形: {part}")),
        }
    }
    let (Some(max), Some([d0, d1]), Some(lead)) = (max, default, lead) else { return Err(format!("CPINFO の欄が足りない: {text}")) };
    let lead: Vec<String> = lead.iter().map(|byte| format!("0x{byte:02x}")).collect();
    Ok(format!("PageInfo {{ max_char_size: {max}, default_char: [0x{d0:02x}, 0x{d1:02x}], lead_byte: [{}] }}", lead.join(", ")))
}

/// guest/cp932.golden の `cpinfo` と `api.page.*` の行から、コードページの表の Rust の文を作る。
pub fn pages(golden: &str) -> Result<String, String> {
    let mut out = String::from("// guest/cp932.golden から crates/sake/build/cp932.rs が作った表。手で書き換えない。\n\n");
    let fail = |error: std::fmt::Error| error.to_string();
    let cpinfo = golden.lines().find_map(|line| line.strip_prefix("cpinfo=1 ")).ok_or("cpinfo=1 の行が無い")?;
    writeln!(out, "/// GetCPInfo(932) の CPINFO。\npub(crate) static CP932_INFO: PageInfo = {};\n", page_info(cpinfo)?).map_err(fail)?;
    let mut rows = Vec::new();
    for line in golden.lines() {
        let Some(rest) = line.strip_prefix("api.page.") else { continue };
        let (number, result) = rest.split_once('=').ok_or_else(|| format!("api.page の形: {line}"))?;
        let number = u32::from_str_radix(number, 16).map_err(|error| format!("{number}: {error}"))?;
        let row = match result.split_once(' ') {
            Some(("0", "0057")) => format!("    ({number}, None),"),
            Some(("1", rest)) => {
                let info = rest.strip_prefix("0000 ").ok_or_else(|| format!("api.page の成功の形: {line}"))?;
                format!("    ({number}, Some({})),", page_info(info)?)
            }
            _ => return Err(format!("api.page の結果が TRUE でも ERROR_INVALID_PARAMETER でもない: {line}")),
        };
        rows.push(row);
    }
    if rows.is_empty() {
        return Err("api.page の行が無い".to_owned());
    }
    writeln!(out, "/// 実機で有無を測ったコードページ (無いものは None)。\nstatic PAGES: [(u32, Option<PageInfo>); {}] = [\n{}\n];", rows.len(), rows.join("\n")).map_err(fail)?;
    Ok(out)
}
