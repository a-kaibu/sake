//! Windows 実機で測ったメニューの行の項目の大きさ (guest/menu.golden) から、sake の表 (`OUT_DIR/menu_table.rs`) を作る。
//! 表の形は crates/sake/src/win/user32/menu/mod.rs と同じ。
//!
//! guest/menu.golden の `proc msg=0x00000094 ... item=0x... ... before=... after=...` の行は WM_UAHMEASUREMENUITEM の
//! UAHMEASUREMENUITEM の 23 語のうちハンドルでない語 (0・1・3・4・5・8・9・10..22) を書いたもの。after の 2 番目 (語 3) が
//! 項目の幅、3 番目 (語 4) が項目の高さ、9 番目 (語 12)・10 番目 (語 13) が文字の幅と高さ、before の 3 番目が既定の処理の前の高さ。
//! guest/menu.rc の SAKECHARS の項目 (番号 1000 から) は一文字ずつで、その行の文字の幅が文字の幅の表になる。
//!
//! 全ての項目で「項目の幅 − 文字の幅」と高さが同じこと、二文字以上の項目 (SAKECHARS の "AB"・"画面") の文字の幅が一文字ずつの
//! 幅の和であることを確かめ、違えばビルドを失敗させる。

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::oem::word;

/// 行の `name=` の後の、`,` で区切った語。
pub fn field(line: &str, name: &str) -> Result<Vec<u32>, String> {
    let start = line.find(&format!(" {name}=")).ok_or_else(|| format!("{name}= が無い: {line}"))?;
    let rest = line.get(start.saturating_add(name.len()).saturating_add(2)..).unwrap_or("");
    let value = rest.split(' ').next().unwrap_or("");
    value.split(',').map(word).collect()
}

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

/// guest/menu.golden と guest/menu.rc から `MENU_CHARS`・`ITEM_PAD`・`ITEM_HEIGHT`・`TEXT_HEIGHT`・`HEIGHT_BEFORE` を作る。
pub fn generate(golden: &str, rc: &str) -> Result<String, String> {
    let items = chars_items(rc)?;
    let mut pad = None;
    let mut heights = None;
    let mut texts: BTreeMap<u32, u32> = BTreeMap::new();
    for line in golden.lines() {
        if !line.starts_with("proc msg=0x00000094 ") {
            continue;
        }
        let after = field(line, "after")?;
        let before = field(line, "before")?;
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
        let [item] = field(line, "item")?[..] else {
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
    for (id, text) in &items {
        let width = *texts.get(id).ok_or_else(|| format!("SAKECHARS の項目 {id} の行が無い"))?;
        if let [unit] = text[..]
            && chars.insert(unit, width).is_some_and(|old| old != width)
        {
            return Err(format!("同じ文字 {unit:#06x} の幅が違う"));
        }
    }
    for (id, text) in &items {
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
    let mut out = String::new();
    let error = |error: std::fmt::Error| error.to_string();
    writeln!(out, "/// メニューの文字 (UTF-16) と幅 (guest/menu.golden の SAKECHARS の一文字の項目。文字の順)。").map_err(error)?;
    write!(out, "static MENU_CHARS: [(u16, u16); {}] = [", chars.len()).map_err(error)?;
    for (unit, width) in &chars {
        write!(out, "({unit:#06x}, {width}),").map_err(error)?;
    }
    out.push_str("];\n");
    writeln!(out, "/// 項目の幅から文字の幅の和を引いた幅 (guest/menu.golden)。\npub const ITEM_PAD: i32 = {pad};").map_err(error)?;
    writeln!(out, "/// 項目と行の高さ (guest/menu.golden)。\npub const ITEM_HEIGHT: i32 = {height};").map_err(error)?;
    writeln!(out, "/// メニューの文字の高さ (guest/menu.golden)。\nconst TEXT_HEIGHT: i32 = {text_height};").map_err(error)?;
    writeln!(out, "/// 既定の処理の前の UAHMEASUREMENUITEM の高さ (guest/menu.golden)。\nconst HEIGHT_BEFORE: i32 = {height_before};").map_err(error)?;
    Ok(out)
}
