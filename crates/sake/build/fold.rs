//! Windows 実機で測った、大小を区別しない比べ方の表 (`OUT_DIR/fold_table.rs`) を作る。
//!
//! 元は、同じとみなす字の仲間 (guest/strfold0.golden から strfold7.golden: 英語版の CI、
//! guest/strfoldja.txt: 日本語版の 808) と、字の働き (guest/strkind.golden)。
//! 表の形は crates/sake/src/win/shlwapi/find.rs と同じ。
//!
//! 表は実機の出力だけから作り、推測で埋めない。範囲の外か順でない行、仲間が自分より大きい行、知らない印、乱択で違いの出た
//! 出力があれば、ビルドを失敗させる。
//!
//! 仲間の行 (書き方は guest/strfold.h): `<初め>-<終わり> =<値>` は全て同じ仲間、`+<値>` は 1 ずつ増える仲間。無い単位は自分だけ。
//! 働きの行 (書き方は guest/strkind.c): `<初め>-<終わり> <印>` で、`i` は重みが無い、`r` は前の字で変わる、`x` は二つ以上の重み。

use crate::emit::Lines;

/// 単位の数。
const UNITS: usize = 0x1_0000;

/// 前の字で変わる印 (win/shlwapi/find/rules.rs の `mark_group` の単位)。表の `r` は全てこれでなければならない。
const MARKS: [u16; 16] =
    [0x2015, 0x3005, 0x3031, 0x3032, 0x3033, 0x3034, 0x3035, 0x303B, 0x309D, 0x309E, 0x30A0, 0x30FC, 0x30FD, 0x30FE, 0xA015, 0xFF70];

/// 16 進の 16 ビット (前置き無し)。
fn unit(text: &str) -> Result<u16, String> {
    u16::from_str_radix(text, 16).map_err(|error| format!("{text}: {error}"))
}

/// `<初め>-<終わり> <残り>` の行。
fn span(line: &str) -> Result<(u16, u16, &str), String> {
    let (units, rest) = line.split_once(' ').ok_or_else(|| format!("空白の無い行: {line}"))?;
    let (from, to) = units.split_once('-').ok_or_else(|| format!("- の無い行: {line}"))?;
    let (from, to) = (unit(from)?, unit(to)?);
    if from > to { Err(format!("終わりが初めより前: {line}")) } else { Ok((from, to, rest)) }
}

/// 仲間の行を、全ての単位の仲間の列にする。
fn classes(text: &str) -> Result<Vec<u16>, String> {
    let mut map: Vec<u16> = (0..=u16::MAX).collect();
    let mut last = 0u16;
    for line in text.lines().filter(|line| *line != "class") {
        let (from, to, rest) = span(line)?;
        let (rising, first) = match rest.split_at_checked(1) {
            Some(("=", value)) => (false, unit(value)?),
            Some(("+", value)) => (true, unit(value)?),
            _ => return Err(format!("= も + も無い行: {line}")),
        };
        if from <= last || first >= from {
            return Err(format!("単位の順でないか、仲間が自分より小さくない行: {line}"));
        }
        for (step, unit) in (from..=to).enumerate() {
            let slot = map.get_mut(usize::from(unit)).ok_or("単位の外")?;
            *slot = if rising { first.checked_add(u16::try_from(step).map_err(|error| error.to_string())?).ok_or_else(|| format!("仲間があふれる行: {line}"))? } else { first };
        }
        last = to;
    }
    Ok(map)
}

/// `map` のうち `plain` と違う単位を、続き (初め、終わり、仲間、増えるか) にまとめる。
fn runs(map: &[u16], plain: &[u16]) -> Result<Vec<(u16, u16, u16, bool)>, String> {
    let mut found: Vec<(u16, u16, u16, bool)> = Vec::new();
    for ((at, &class), &base) in map.iter().enumerate().zip(plain) {
        if class == base {
            continue;
        }
        let unit = u16::try_from(at).map_err(|error| error.to_string())?;
        if let Some((from, to, first, rising)) = found.last_mut() {
            let follows = to.checked_add(1) == Some(unit);
            let steps = unit.wrapping_sub(*from);
            if follows && (from == to || !*rising) && class == *first {
                *to = unit;
                continue;
            }
            if follows && (from == to || *rising) && Some(class) == first.checked_add(steps) {
                *to = unit;
                *rising = true;
                continue;
            }
        }
        found.push((unit, unit, class, false));
    }
    Ok(found)
}

/// 続きの表の Rust。
fn class_table(doc: &str, name: &str, runs: &[(u16, u16, u16, bool)]) -> String {
    let mut out = String::new();
    out.line(format_args!("/// {doc}"));
    out.put(format_args!("static {name}: [ClassRun; {}] = [", runs.len()));
    for (from, to, class, rising) in runs {
        out.put(format_args!("ClassRun {{ from: {from:#06x}, to: {to:#06x}, class: {class:#06x}, rising: {rising} }},"));
    }
    out.push_str("];\n");
    out
}

/// 仲間の表 `CLASSES_WESTERN` と、日本語の設定で違う単位の表 `CLASSES_JAPANESE`、働きの表 `KINDS` を作る。
pub fn generate(western: &str, japanese: &str, kinds: &str) -> Result<String, String> {
    let identity: Vec<u16> = (0..=u16::MAX).collect();
    let (western, japanese) = (classes(western)?, classes(japanese)?);
    if western.len() != UNITS || japanese.len() != UNITS {
        return Err("単位の数が違う".to_owned());
    }
    let mut out = class_table("guest/strfold0.golden から strfold7.golden の、自分より小さい仲間を持つ単位。", "CLASSES_WESTERN", &runs(&western, &identity)?);
    out.push_str(&class_table("guest/strfoldja.txt の、`CLASSES_WESTERN` と仲間の違う単位。", "CLASSES_JAPANESE", &runs(&japanese, &western)?));
    let mut found = Vec::new();
    let mut lines = kinds.lines();
    if lines.next() != Some("kind") {
        return Err("働きの表が kind で始まらない".to_owned());
    }
    for line in lines.by_ref() {
        if line.starts_with("plain=") {
            break;
        }
        let (from, to, mark) = span(line)?;
        let kind = match mark {
            "i" => "Ignored",
            "x" => "Loose",
            "r" if (from..=to).all(|unit| MARKS.contains(&unit)) => continue,
            _ => return Err(format!("知らない印か、組の無い印: {line}")),
        };
        if found.last().is_some_and(|&(_, last, _)| last >= from) {
            return Err(format!("単位の順でない行: {line}"));
        }
        found.push((from, to, kind));
    }
    if !lines.any(|line| line == "different=0x00000000") {
        return Err("平らな字の乱択で違いが出たか、確かめていない".to_owned());
    }
    out.line(format_args!("/// guest/strkind.golden の、平らでも印でもない単位の働き。"));
    out.put(format_args!("static KINDS: [KindRun; {}] = [", found.len()));
    for (from, to, kind) in found {
        out.put(format_args!("KindRun {{ from: {from:#06x}, to: {to:#06x}, kind: Kind::{kind} }},"));
    }
    out.push_str("];\n");
    Ok(out)
}
