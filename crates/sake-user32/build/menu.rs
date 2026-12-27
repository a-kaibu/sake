//! Windows 実機で測ったメニューの行の項目の大きさから、sake の表 (`OUT_DIR/menu_table.rs`) を作る。
//!
//! 読むのは 1252 の CI の guest/menu.golden と、932 の日本語版 Windows の guest/menu.ja-golden・guest/menuchars.ja-golden。
//! 表の形は crates/sake-user32/src/menu/font.rs と同じ。
//!
//! guest/menu.golden の `proc msg=0x00000094 ... item=0x... ... before=... after=...` の行は WM_UAHMEASUREMENUITEM の
//! UAHMEASUREMENUITEM の 23 語のうちハンドルでない語 (0・1・3・4・5・8・9・10..22) を書いたもの。after の 2 番目 (語 3) が
//! 項目の幅、3 番目 (語 4) が項目の高さ、9 番目 (語 12)・10 番目 (語 13) が文字の幅と高さ、before の 3 番目が既定の処理の前の高さ。
//! guest/menu.rc の SAKECHARS の項目 (番号 1000 から) は一文字ずつで、その行の文字の幅が文字の幅の表になる。
//!
//! 全ての項目で「項目の幅 − 文字の幅」と高さが同じこと、二文字以上の項目 (SAKECHARS の "AB"・"画面") の文字の幅が一文字ずつの
//! 幅の和であることを確かめ、違えばビルドを失敗させる。guest/menuchars.ja-golden (書き方は guest/menuchars.c) は 932 の全ての
//! 文字の幅で、二度測った文字の幅が同じことと、測っていない符号が無いことも確かめる。
//!
//! 隣り合う文字の字詰めは guest/menupairs.golden (1252)・menupairs.ja-golden (932) の組の行から読み、漢字の組に字詰めが無いことを
//! guest/menukanji.txt (808) で確かめる。

use std::collections::{BTreeMap, BTreeSet};

use sake_tablegen::{Lines, words};

/// guest/menu.rc の SAKECHARS の項目: 番号から名前 (UTF-16)。
fn chars_items(rc: &str) -> Result<BTreeMap<u32, Vec<u16>>, String> {
    let mut items = BTreeMap::new();
    let mut inside = false;
    for line in rc.lines() {
        let line = line.trim();
        if line == "SAKECHARS MENU" {
            inside = true;
            continue;
        }
        if !inside {
            continue;
        }
        if line == "END" {
            break;
        }
        let Some(rest) = line.strip_prefix("MENUITEM \"") else { continue };
        let (quoted, id) = rest.rsplit_once("\", ").ok_or_else(|| format!("形の違う項目: {line}"))?;
        let text = quoted.replace("\"\"", "\"").replace("\\\\", "\\");
        let id: u32 = id.parse().map_err(|error| format!("{line}: {error}"))?;
        items.insert(id, text.encode_utf16().collect());
    }
    if items.is_empty() {
        return Err("SAKECHARS の項目が無い".to_owned());
    }
    Ok(items)
}

/// 一つの機械のメニューの書体で測ったもの。
struct Font {
    /// 文字 (UTF-16) と幅。
    chars: BTreeMap<u16, u32>,
    /// 隣り合う文字 (UTF-16) の組と、字詰めで変わる幅 (負なら狭い)。
    pairs: BTreeMap<(u16, u16), i16>,
    /// 項目の幅から文字の幅の和を引いた幅・項目の高さ・文字の高さ。
    item: [u32; 3],
    /// 既定の処理の前の高さ。
    height_before: u32,
}

/// guest/menu.c の出力と guest/menu.rc の SAKECHARS の項目から、書体の幅と高さを読む。
fn measured(golden: &str, items: &BTreeMap<u32, Vec<u16>>) -> Result<Font, String> {
    let mut pad = None;
    let mut heights = None;
    let mut texts: BTreeMap<u32, u32> = BTreeMap::new();
    for line in golden.lines() {
        if !line.starts_with("proc msg=0x00000094 ") {
            continue;
        }
        let after = words(line, "after")?;
        let before = words(line, "before")?;
        let [_, _, width, height, _, _, _, _, _, text, text_height, ..] = after.as_slice() else {
            return Err(format!("after の語が足りない: {line}"));
        };
        let [_, _, _, height_before, ..] = before.as_slice() else {
            return Err(format!("before の語が足りない: {line}"));
        };
        let this = width.checked_sub(*text).ok_or_else(|| format!("項目の幅が文字の幅より小さい: {line}"))?;
        if *pad.get_or_insert(this) != this {
            return Err(format!("項目の幅と文字の幅の差が他と違う: {line}"));
        }
        let these = (*height, *text_height, *height_before);
        if *heights.get_or_insert(these) != these {
            return Err(format!("高さが他と違う: {line}"));
        }
        let [item] = words(line, "item")?[..] else {
            return Err(format!("item が一つでない: {line}"));
        };
        if items.contains_key(&item) {
            texts.insert(item, *text);
        }
    }
    let (Some(pad), Some((height, text_height, height_before))) = (pad, heights) else {
        return Err("WM_UAHMEASUREMENUITEM の行が無い".to_owned());
    };
    let mut chars: BTreeMap<u16, u32> = BTreeMap::new();
    for (id, text) in items {
        let width = *texts.get(id).ok_or_else(|| format!("SAKECHARS の項目 {id} の行が無い"))?;
        if let [unit] = text[..]
            && chars.insert(unit, width).is_some_and(|old| old != width)
        {
            return Err(format!("同じ文字 {unit:#06x} の幅が違う"));
        }
    }
    for (id, text) in items {
        if text.len() < 2 {
            continue;
        }
        let mut sum = 0u32;
        for unit in text {
            sum = sum.saturating_add(*chars.get(unit).ok_or_else(|| format!("項目 {id} の文字 {unit:#06x} の一文字の項目が無い"))?);
        }
        if texts.get(id) != Some(&sum) {
            return Err(format!("項目 {id} の文字の幅が一文字ずつの幅の和でない"));
        }
    }
    Ok(Font { chars, pairs: BTreeMap::new(), item: [pad, height, text_height], height_before })
}

/// guest/menusym.golden の記号の項目 (一文字ずつ) の幅を `font` に足す。項目の幅から余白を引いた幅が文字の幅で、前に測った文字
/// ("A" と "+") の幅と、項目の高さが他の項目と同じことを確かめる。
fn symbols(font: &mut Font, golden: &str) -> Result<(), String> {
    let [pad, height, _] = font.item;
    let mut lines = golden.lines();
    while let Some(line) = lines.next() {
        let (name, _) = line.split_once(" ok=0x00000001").ok_or_else(|| format!("記号の項目の行でない: {line}"))?;
        let unit = u32::from_str_radix(name.trim_start_matches("0x"), 16).map_err(|error| format!("{line}: {error}"))?;
        let unit = u16::try_from(unit).map_err(|error| format!("{line}: {error}"))?;
        let mut next = |key: &str| -> Result<u32, String> {
            let line = lines.next().ok_or_else(|| format!("{name} の {key} の行が無い"))?;
            let value = line.trim().strip_prefix(key).and_then(|rest| rest.strip_prefix("=0x")).ok_or_else(|| format!("{key} の行でない: {line}"))?;
            u32::from_str_radix(value, 16).map_err(|error| format!("{line}: {error}"))
        };
        let width = next("width")?.checked_sub(pad).ok_or_else(|| format!("{name} の項目の幅が余白より小さい"))?;
        if next("height")? != height {
            return Err(format!("{name} の項目の高さが他と違う"));
        }
        insert(&mut font.chars, unit, width)?;
    }
    Ok(())
}

/// 文字の幅を一つ足す。前に測った幅と違えば失敗。
fn insert(chars: &mut BTreeMap<u16, u32>, unit: u16, width: u32) -> Result<(), String> {
    if *chars.entry(unit).or_insert(width) == width { Ok(()) } else { Err(format!("文字 {unit:#06x} の幅が測るたびに違う")) }
}

/// guest/menuchars.ja-golden の "text.<name>" の行の [項目の幅 - 文字の幅、項目の高さ、文字の高さ] と文字の幅。
fn text_line(golden: &str, name: &str) -> Result<([u32; 3], u32), String> {
    let start = format!("text.{name} ");
    let line = golden.lines().find(|line| line.starts_with(&start)).ok_or_else(|| format!("{start}の行が無い"))?;
    let one = |key: &str| -> Result<u32, String> {
        let words = words(line, key)?;
        words.first().copied().ok_or_else(|| format!("{key} が空: {line}"))
    };
    let text = one("text")?;
    let pad = one("item")?.checked_sub(text).ok_or_else(|| format!("項目の幅が文字の幅より小さい: {line}"))?;
    Ok(([pad, one("height")?, one("text_height")?], text))
}

/// 932 の全ての文字の幅 (guest/menuchars.ja-golden の "single" と "row.LL" の行と、`&&` の描く `&`) を `font` に足す。
/// `decoded` は 932 の符号 (1 バイトか、先頭のバイト × 256 + 続きのバイト) から UTF-16 (guest/cp932.golden)。
fn japanese_chars(font: &mut Font, golden: &str, decoded: &BTreeMap<u16, u16>) -> Result<(), String> {
    let mut codes = BTreeSet::new();
    for line in golden.lines() {
        if line.starts_with("odd.") || line.starts_with("measured.wrong") {
            return Err(format!("一文字の項目の形が他と違う: {line}"));
        }
        let Some((name, runs)) = line.split_once(' ') else { continue };
        let lead = match name.strip_prefix("row.") {
            Some(lead) => hex(lead)?,
            None if name == "single" => 0,
            None => continue,
        };
        for run in runs.split(' ') {
            let (bytes, width) = run.split_once(':').ok_or_else(|| format!("幅が無い: {run}"))?;
            let (first, last) = bytes.split_once('-').ok_or_else(|| format!("範囲でない: {run}"))?;
            for trail in hex(first)?..=hex(last)? {
                let code = u16::from_be_bytes([lead, trail]);
                let unit = *decoded.get(&code).ok_or_else(|| format!("932 で変換できない {code:#06x}"))?;
                insert(&mut font.chars, unit, u32::from(hex(width)?))?;
                codes.insert(code);
            }
        }
    }
    // 測らない符号は、一文字では書けない & と、制御文字と、機械ごとに違う外字 (先頭のバイト F0 から F9) だけ。
    let missing = decoded.keys().find(|&&code| !codes.contains(&code) && code != u16::from(b'&') && !(code < 0x20 || (0xF000..0xFA00).contains(&code)));
    if let Some(code) = missing {
        return Err(format!("932 の {code:#06x} の幅が無い"));
    }
    let texts = ["AB", "tab", "amp.only_two"].map(|name| text_line(golden, name));
    let [ab, tab, ampersand] = texts;
    let ((ab_item, ab), (tab_item, tab), (ampersand_item, ampersand)) = (ab?, tab?, ampersand?);
    if [ab_item, tab_item, ampersand_item] != [font.item; 3] {
        return Err("guest/menuchars.ja-golden の項目の大きさが guest/menu.ja-golden と違う".to_owned());
    }
    let tab = tab.checked_sub(ab).ok_or("タブを挟んだ名前が狭い")?;
    insert(&mut font.chars, u16::from(b'\t'), tab)?;
    insert(&mut font.chars, u16::from(b'&'), ampersand)
}

/// guest/menupairs.c の出力 `golden` の 0x20 から 0x7E の幅 ("ascii" の行) を `font` の幅と突き合わせて足し、字詰めの組
/// ("pair.XX" と "wide.XX" の行) を足す。`decoded` は文字のバイトから UTF-16。
fn pairs(font: &mut Font, golden: &str, decoded: &BTreeMap<u16, u16>) -> Result<(), String> {
    let char_of = |bytes: &str| -> Result<u16, String> {
        let code = u16::from_str_radix(bytes, 16).map_err(|error| format!("{bytes}: {error}"))?;
        decoded.get(&code).copied().ok_or_else(|| format!("変換できない {code:#06x}"))
    };
    if !golden.trim_end().ends_with("menupairs: end") {
        return Err("組の幅の出力が途中で終わっている".to_owned());
    }
    let mut ascii = 0u32;
    for line in golden.lines() {
        if line.starts_with("measured.wrong") {
            return Err(format!("計れなかった項目がある: {line}"));
        }
        let Some((name, rest)) = line.split_once(' ') else { continue };
        if name == "ascii" {
            for one in rest.split(' ') {
                let (unit, width) = one.split_once(':').ok_or_else(|| format!("幅が無い: {one}"))?;
                insert(&mut font.chars, char_of(unit)?, u32::from(hex(width)?))?;
                ascii = ascii.saturating_add(1);
            }
            continue;
        }
        let Some(("pair" | "wide", before)) = name.split_once('.') else { continue };
        let before = char_of(before)?;
        for one in rest.split(' ') {
            let (unit, kern) = one.split_once(':').ok_or_else(|| format!("差が無い: {one}"))?;
            let kern: i16 = kern.parse().map_err(|error| format!("{one}: {error}"))?;
            let pair = (before, char_of(unit)?);
            if *font.pairs.entry(pair).or_insert(kern) != kern {
                return Err(format!("組 {pair:#06x?} の字詰めが測るたびに違う"));
            }
        }
    }
    if ascii == 95 { Ok(()) } else { Err(format!("0x20 から 0x7E の幅が {ascii} 文字しか無い")) }
}

/// guest/menukanji.txt の、漢字と他の文字の組に字詰めが無いことを確かめる。
fn no_kanji_pairs(measured: &str) -> Result<(), String> {
    match measured.lines().find(|line| line.starts_with("kanji.") || line.starts_with("measured.wrong")) {
        Some(line) => Err(format!("漢字の組に字詰めがある: {line}")),
        None if measured.trim_end().ends_with("menukanji: end") => Ok(()),
        None => Err("漢字の組の出力が途中で終わっている".to_owned()),
    }
}

fn hex(text: &str) -> Result<u8, String> {
    u8::from_str_radix(text, 16).map_err(|error| format!("{text}: {error}"))
}

/// `font` の [`MenuFont`] の静的な値を書く。
fn write_font(out: &mut String, name: &str, source: &str, font: &Font) {
    out.line(format_args!("/// メニューの文字 (UTF-16) と幅 ({source})。文字の順。"));
    out.put(format_args!("static {name}_CHARS: [(u16, u16); {}] = [", font.chars.len()));
    for (unit, width) in &font.chars {
        out.put(format_args!("({unit:#06x}, {width}),"));
    }
    out.push_str("];\n");
    out.line(format_args!("/// メニューの隣り合う文字の組と、字詰めで変わる幅 ({source})。組の順。"));
    out.put(format_args!("static {name}_PAIRS: [((u16, u16), i16); {}] = [", font.pairs.len()));
    for ((before, unit), kern) in &font.pairs {
        out.put(format_args!("(({before:#06x}, {unit:#06x}), {kern}),"));
    }
    out.push_str("];\n");
    let before = font.height_before;
    out.line(format_args!("/// {source} のメニューの書体。\nstatic {name}: MenuFont = MenuFont {{ chars: &{name}_CHARS, pairs: &{name}_PAIRS, height_before: {before} }};"));
}

/// 測った出力。
pub struct Sources<'a> {
    /// guest/menu.golden (CI の 1252 の Windows)。
    pub western: &'a str,
    /// guest/menu.ja-golden (808 の日本語版 Windows)。
    pub japanese: &'a str,
    /// guest/menuchars.ja-golden (808 の日本語版 Windows の、932 の全ての文字)。
    pub japanese_chars: &'a str,
    /// guest/menupairs.golden (CI の 1252 の Windows の、文字の組)。
    pub western_pairs: &'a str,
    /// guest/menupairs.ja-golden (808 の日本語版 Windows の、文字の組)。
    pub japanese_pairs: &'a str,
    /// guest/menukanji.txt (808 の日本語版 Windows の、漢字の組)。
    pub kanji: &'a str,
    /// guest/menu.rc。
    pub rc: &'a str,
    /// guest/menusym.golden (CI の 1252 の Windows の、記号の項目の大きさ)。
    pub western_symbols: &'a str,
    /// guest/menusym.ja-golden (808 の日本語版 Windows の、記号の項目の大きさ)。
    pub japanese_symbols: &'a str,
}

/// `WESTERN`・`JAPANESE` (`MenuFont`) と、どちらの書体でも同じ `ITEM_PAD`・`ITEM_HEIGHT`・`TEXT_HEIGHT` を作る。
pub fn generate(sources: &Sources<'_>, decoded: &BTreeMap<u16, u16>) -> Result<String, String> {
    let items = chars_items(sources.rc)?;
    let mut western = measured(sources.western, &items)?;
    let mut japanese = measured(sources.japanese, &items)?;
    japanese_chars(&mut japanese, sources.japanese_chars, decoded)?;
    symbols(&mut western, sources.western_symbols)?;
    symbols(&mut japanese, sources.japanese_symbols)?;
    pairs(&mut western, sources.western_pairs, decoded)?;
    pairs(&mut japanese, sources.japanese_pairs, decoded)?;
    no_kanji_pairs(sources.kanji)?;
    if western.item != japanese.item {
        return Err("項目の余白か高さが 1252 と 932 の機械で違う".to_owned());
    }
    let [pad, height, text_height] = western.item;
    let mut out = String::new();
    write_font(&mut out, "WESTERN", "guest/menu.golden と guest/menupairs.golden", &western);
    write_font(&mut out, "JAPANESE", "guest/menu.ja-golden・menuchars.ja-golden・menupairs.ja-golden", &japanese);
    out.line(format_args!("/// 項目の幅から文字の幅の和を引いた幅 (guest/menu.golden)。\npub const ITEM_PAD: i32 = {pad};"));
    out.line(format_args!("/// 項目と行の高さ (guest/menu.golden)。\npub const ITEM_HEIGHT: i32 = {height};"));
    out.line(format_args!("/// メニューの文字の高さ (guest/menu.golden)。\npub(super) const TEXT_HEIGHT: i32 = {text_height};"));
    Ok(out)
}
