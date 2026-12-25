//! Delphi のフォームが使う絵と書体の表を、日本語版 Windows 実機の出力から作る: 系のビットマップ OBM_CHECKBOXES
//! (guest/wizfont.ja-golden) と、ビットマップの書体 "MS Sans Serif" の寸法 (guest/wiztext.ja-golden) と、その書体が借りる記号とかなの幅 (guest/linkdraw.ja-golden)。

use sake_tablegen::{debug_table, u32_table};
use crate::indexed::{MARK, value_error};
use sake_tablegen::hex;

/// `name=VALUE` の欄の値 (行は空白で分けた欄の並び)。
fn field(line: &str, name: &str) -> Result<u32, String> {
    let found = line.split(' ').find_map(|part| part.strip_prefix(name).and_then(|rest| rest.strip_prefix('=')));
    hex(found.ok_or_else(|| format!("{name} の無い行: {line}"))?)
}

/// 見出し `boxes=` から後の行から `CHECK_BOXES_SIZE` (幅と高さ)、`CHECK_BOXES_COLORS` (0x00RRGGBB の色)、
/// `CHECK_BOXES_PIXELS` (上の行からの色の番号) を作る。32 ビットの装置のビットマップでないか、行か列の数が大きさと違うか、
/// 最後のエラーを変えたなら失敗。
pub fn check_boxes(golden: &str) -> Result<String, String> {
    let mut lines = golden.lines().skip_while(|line| !line.starts_with("boxes="));
    let mut next = || lines.next().ok_or("途中で終わる");
    let (made, error) = value_error(next()?.trim_start_matches("boxes="))?;
    let object = next()?;
    if (made, error) != (1, MARK) || field(object, "bits")? != 32 || field(object, "planes")? != 1 || field(object, "error")? != MARK {
        return Err(format!("測った形でない: {object}"));
    }
    let (width, height) = (field(object, "width")?, field(object, "height")?);
    if value_error(next()?.trim_start_matches("pixels="))? != (height.cast_signed(), MARK) {
        return Err("読んだ行の数が高さと違う".to_owned());
    }
    let mut pixels: Vec<u8> = Vec::new();
    for _ in 0..height {
        let row = next()?.as_bytes();
        if u32::try_from(row.len()).ok() != Some(width) {
            return Err(format!("行の幅が {width} でない: {}", row.len()));
        }
        for &name in row {
            pixels.push(name.checked_sub(b'a').ok_or("色の名前でない")?);
        }
    }
    let mut colors: Vec<u32> = Vec::new();
    while let Some(color) = next()?.strip_prefix("color=") {
        colors.push(hex(color)?);
    }
    if pixels.iter().any(|&pixel| usize::from(pixel) >= colors.len()) {
        return Err("色の表の外の番号".to_owned());
    }
    let mut out = format!("/// OBM_CHECKBOXES の幅と高さ (guest/wizfont.ja-golden から build.rs が作る)。\npub const CHECK_BOXES_SIZE: (u32, u32) = ({width}, {height});\n");
    out.push_str(&u32_table("OBM_CHECKBOXES の色 (0x00RRGGBB)。", "CHECK_BOXES_COLORS", &colors));
    out.push_str(&debug_table("OBM_CHECKBOXES の画素 (上の行から、CHECK_BOXES_COLORS の番号)。", "pub static CHECK_BOXES_PIXELS", "u8", &pixels));
    Ok(out)
}

/// 2 桁ずつの 16 進の並びのバイト。
fn bytes(text: &str) -> Result<Vec<u8>, String> {
    let pairs: Vec<char> = text.trim_end().chars().collect();
    let pair = |pair: &[char]| u8::from_str_radix(&pair.iter().collect::<String>(), 16).map_err(|error| format!("16 進でない {pair:?}: {error}"));
    pairs.chunks(2).map(pair).collect()
}

/// 見出し `sans.11` の後、次の書体の見出しまでの行。
fn raster_section(golden: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut inside = false;
    for line in golden.lines() {
        if inside && !line.starts_with("gothic.") {
            found.push(line);
        } else {
            inside = line == "sans.11";
        }
    }
    found
}

/// 測っていない文字の印。
const UNMEASURED: u8 = 0xFF;

/// 見出し `sans.11` から次の書体の見出しまでの行から、"MS Sans Serif" の高さ -11 の `RASTER_METRICS` (TEXTMETRICA の 53 バイト) と
/// `RASTER_ADVANCES` (1 バイトの文字の送り幅、測っていない文字は 0xFF。0x81 の幅は 0) を作る。
///
/// この書体は 1252 の文字を持ち、二バイトの文字も一バイトずつ並べるので、第一バイト L と第二バイト T の幅は L の幅と T の幅の和になる。
/// ASCII は DrawTextW の一文字ずつの幅から、他のバイトは和から引いて求め、測った全ての組が和になることも確かめる。
pub fn raster(golden: &str) -> Result<String, String> {
    let lines = raster_section(golden);
    let metrics = bytes(lines.get(1).ok_or("寸法の行が無い")?)?;
    let mut advances = [UNMEASURED; 256];
    let mut draws = 0u8;
    let mut raw = false;
    let mut pairs: Vec<(u32, Vec<u8>)> = Vec::new();
    for line in lines {
        if let Some(flags) = line.strip_prefix("flags=") {
            raw = hex(flags)? & 0x800 != 0;
            draws = 0;
        } else if raw && line.starts_with("draw=") {
            draws = draws.checked_add(1).ok_or("一文字の行が多い")?;
            if (0x20..0x7F).contains(&draws) {
                let width = u8::try_from(field(line, "right")?).map_err(|error| error.to_string())?;
                *advances.get_mut(usize::from(draws)).ok_or("表の外")? = width;
            }
        } else if let Some(row) = line.strip_prefix("lead=") {
            let (lead, row) = row.split_once(' ').ok_or("幅の無い行")?;
            pairs.push((hex(lead)?, bytes(row)?));
        }
    }
    let letter = usize::from(b'A');
    let width = |advances: &[u8; 256], byte: usize| advances.get(byte).copied().ok_or("表の外".to_owned());
    for (lead, row) in &pairs {
        let lead = usize::try_from(*lead).map_err(|error| error.to_string())?;
        let known = row.get(letter.wrapping_sub(0x40)).ok_or("短い行")?.checked_sub(width(&advances, letter)?).ok_or("和が小さい")?;
        *advances.get_mut(lead).ok_or("表の外")? = known;
        for (trail, sum) in (0x7Fusize..).zip(row.iter().skip(0x3F)) {
            *advances.get_mut(trail).ok_or("表の外")? = sum.checked_sub(known).ok_or("和が小さい")?;
        }
    }
    for (lead, row) in &pairs {
        let lead = width(&advances, usize::try_from(*lead).map_err(|error| error.to_string())?)?;
        for (trail, sum) in (0x40usize..).zip(row) {
            if u16::from(lead).saturating_add(u16::from(width(&advances, trail)?)) != u16::from(*sum) {
                return Err(format!("{trail:#x} の幅が和にならない"));
            }
        }
    }
    let mut out = debug_table("高さ -11 の \"MS Sans Serif\" の TEXTMETRICA (guest/wiztext.ja-golden から build.rs が作る)。", "const RASTER_METRICS", "u8", &metrics);
    for (name, at) in [("RASTER_HEIGHT", 0usize), ("RASTER_AVERAGE", 20)] {
        let word = metrics.get(at..).and_then(|rest| rest.first_chunk::<4>()).ok_or("短い寸法")?;
        out.push_str(&format!("/// TEXTMETRICA の {at} バイト目の LONG。\nconst {name}: i32 = {};\n", i32::from_le_bytes(*word)));
    }
    out.push_str(&debug_table("高さ -11 の \"MS Sans Serif\" の 1 バイトの文字の送り幅。測っていない文字は 0xFF。", "static RASTER_ADVANCES", "u8", &advances));
    Ok(out)
}

/// 見出し `sans.` か `gothic.` の書体ごとに、DrawTextW の一文字ずつの行から制御文字の幅の表 `CONTROL_ADVANCES` (大きさ、合成の太字、
/// 33 個の幅) を作る。大きさ 0 はビットマップの書体。幅の並びは 1 から 0x1F の文字を番号の所に、0x7F を終わりに置く。二つの旗の幅が違えば失敗。
pub fn controls(golden: &str) -> Result<String, String> {
    let mut out = String::from("/// 制御文字の幅 (大きさ (0 はビットマップの書体)、合成の太字、1 から 0x1F と終わりの 0x7F の幅)。guest/wiztext.ja-golden から build.rs が作る。\nstatic CONTROL_ADVANCES: [(u32, bool, [u8; 33]); 5] = [\n");
    let mut found: Vec<(u32, bool, Vec<[u8; 33]>)> = Vec::new();
    let mut code = 0usize;
    for line in golden.lines() {
        if let Some(size) = line.strip_prefix("gothic.") {
            let (size, bold) = size.strip_suffix(".bold").map_or((size, false), |size| (size, true));
            found.push((size.parse().map_err(|error| format!("大きさ {size}: {error}"))?, bold, Vec::new()));
        } else if line.starts_with("sans.") {
            found.push((0, false, Vec::new()));
        } else if line.starts_with("flags=") {
            code = 0;
            found.last_mut().ok_or("書体の無い旗")?.2.push([0; 33]);
        } else if line.starts_with("draw=") {
            code = code.checked_add(1).ok_or("一文字の行が多い")?;
            let place = if code == 0x7F { 32 } else { code };
            let row = found.last_mut().and_then(|font| font.2.last_mut()).ok_or("旗の無い行")?;
            if place < 32 || code == 0x7F {
                *row.get_mut(place).ok_or("表の外")? = u8::try_from(field(line, "right")?).map_err(|error| error.to_string())?;
            }
        }
    }
    for (size, bold, rows) in &found {
        let first = rows.first().ok_or("旗の無い書体")?;
        if rows.iter().any(|row| row != first) {
            return Err(format!("旗で幅が違う: {size}"));
        }
        out.push_str(&format!("    ({size}, {bold}, {first:?}),\n"));
    }
    out.push_str("];\n");
    Ok(out)
}

/// CP932 の第一バイト `lead` の、対応のある組の UTF-16 の文字を第二バイト 0x40 から順に (guest/cp932.golden の `dbcs.` の行)。
fn letters(code_page: &str, lead: u32) -> Result<Vec<u16>, String> {
    let name = format!("dbcs.{lead:02x}=");
    let row = code_page.lines().find_map(|line| line.strip_prefix(name.as_str())).ok_or_else(|| format!("{name} の行が無い"))?;
    let mut found = Vec::new();
    for (trail, unit) in row.split_whitespace().enumerate() {
        if trail >= 0x40 && unit != "----" {
            found.push(u16::from_str_radix(unit, 16).map_err(|error| format!("{unit}: {error}"))?);
        }
    }
    Ok(found)
}

/// guest/linkdraw.ja-golden の `sans.11` の、第一バイト 0x81-0x84 (記号・英数字・かな・ギリシャ文字・キリル文字・罫線) の幅の並びと、
/// guest/cp932.golden の文字の並びから、文字の順の表 `LINKED_ADVANCES` を作る。
pub fn linked(golden: &str, code_page: &str) -> Result<String, String> {
    let mut found: Vec<(u16, u8)> = Vec::new();
    for line in raster_section(golden) {
        let Some((lead, runs)) = line.strip_prefix("lead ").and_then(|line| line.split_once(' ')) else { continue };
        let lead = hex(lead)?;
        if !(0x81..=0x84).contains(&lead) {
            continue;
        }
        let mut widths: Vec<u8> = Vec::new();
        for run in runs.split_whitespace() {
            let (width, rest) = run.split_once('/').ok_or("高さの無い幅")?;
            let count = rest.split_once('*').ok_or("数の無い幅")?.1.parse::<usize>().map_err(|error| error.to_string())?;
            widths.extend(std::iter::repeat_n(width.parse::<u8>().map_err(|error| error.to_string())?, count));
        }
        let letters = letters(code_page, lead)?;
        if letters.len() != widths.len() {
            return Err(format!("{lead:#x} の文字が {} で幅が {}", letters.len(), widths.len()));
        }
        found.extend(letters.into_iter().zip(widths));
    }
    found.sort_unstable();
    if found.windows(2).any(|pair| matches!(pair, [(one, _), (next, _)] if one == next)) {
        return Err("同じ文字の幅が二つある".to_owned());
    }
    Ok(debug_table("\"MS Sans Serif\" の高さ -11 で測る、CP932 の第一バイト 0x81-0x84 の文字と幅 (文字の順。guest/linkdraw.ja-golden から build.rs が作る)。", "static LINKED_ADVANCES", "(u16, u8)", &found))
}
