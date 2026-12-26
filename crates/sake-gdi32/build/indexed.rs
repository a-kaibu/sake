//! Windows 実機で測った番号ごとの値 (GetDeviceCaps は
//! guest/devcaps.golden) から、sake の表を作る。
//!
//! 表は実機の出力だけから作り、推測で埋めない。出力が表の形に収まらなければ (DC の種類で違う値、最後のエラーを変える番号)、
//! ビルドを失敗させる。表の形は crates/sake-gdi32/src/device.rs の `DEVICE_CAPS` と同じ。
//!
//! guest/devcaps.golden の行 (書き方は guest/devcaps.c):
//! - screen.I=V error=E と memory.I=V error=E: 画面とメモリの DC の番号 0x00-0x7F (と 0x80・0x100・-1)。
//! - differs.K.I=V error=E: DC の種類 K で画面の DC と違う番号 (在れば失敗)。
//! - odd.K.I=V error=E: 0x00-0x7F の外の 0 でない値か最後のエラーを変える番号 (在れば失敗)。
//! - nodc.I=V error=E と null.I=V error=E: DC でないハンドルと NULL。
//!
//! guest/palette.golden の行 (書き方は guest/palette.c) からは、標準のパレット (DEFAULT_PALETTE) の項目を取る:
//! - default.count=N error=E: GetPaletteEntries(NULL) の項目の数。
//! - default: V0 V1 .. 0xeeeeeeee: 読んだ項目と、その後の書かれなかった印。
//!
//! guest/stock.golden の `stock.I:` の節 (書き方は guest/stock.c) からは、標準のオブジェクトの表を作る:
//! - present=V error=E: GetStockObject が NULL でないか。
//! - type=T error=E: GetObjectType。
//! - object: W0 W1 .. 0xeeeeeeee: GetObjectA が書いた中身 (ブラシは LOGBRUSH、ペンは LOGPEN、ビットマップは BITMAP)。
//! - font: W0 .. W6 face=NAME nul: LOGFONTA の名前の前の 7 語と、名前。

use std::collections::BTreeMap;
use sake_tablegen::{Lines, MARK, hex, signed, value_error};

/// GetDeviceCaps の測った番号の範囲 (両端を含む。guest/devcaps.c の scan)。
const SCANNED_CAPS: (i32, i32) = (-0x100, 0x200);
/// GetDeviceCaps の表の番号の数 (0x00-0x7F)。
const CAPS: usize = 0x80;

/// guest/dibcaps.golden で比べた、メモリ DC に選ぶビットマップの種類。
const SELECTED_KINDS: [&str; 7] = ["dib8", "dib16", "dib24", "dib32", "dib24.topdown", "compatible", "restored"];

/// guest/dibcaps.golden の、ビットマップを選んだメモリ DC の値が全ての種類と番号で画面の DC と同じ (違う番号の行が無い)
/// ことを確かめる (表を一つにできる根拠)。
fn selected_caps_match_screen(golden: &str) -> Result<(), String> {
    for line in golden.lines() {
        if line.starts_with("differs.") || line.starts_with("odd.") {
            return Err(format!("ビットマップを選んだメモリ DC が画面の DC と違う番号: {line}"));
        }
    }
    for kind in SELECTED_KINDS {
        if !golden.lines().any(|line| line == format!("{kind}: scanned")) {
            return Err(format!("{kind} を比べた行が無い"));
        }
    }
    Ok(())
}

/// guest/devcaps.golden から `DEVICE_CAPS` (番号 0x00-0x7F の値) と、測った番号の範囲、DC でないハンドルの
/// 最後のエラーを作る。guest/dibcaps.golden で、ビットマップを選んだメモリ DC も同じ表であることを確かめる。
pub fn device_caps(golden: &str, selected: &str) -> Result<String, String> {
    selected_caps_match_screen(selected)?;
    let mut kinds: BTreeMap<&str, BTreeMap<i32, (i32, u32)>> = BTreeMap::new();
    for line in golden.lines() {
        if line.starts_with("differs.") || line.starts_with("odd.") {
            return Err(format!("表の形に収まらない番号: {line}"));
        }
        let Some((name, rest)) = line.split_once(".0x") else {
            if line.starts_with("release") || line.starts_with("delete") || line.starts_with("class.") || line.starts_with("window.") || line.starts_with("destroy") || line == "devcaps: exit" {
                continue;
            }
            return Err(format!("読めない行: {line}"));
        };
        let (index, rest) = rest.split_once('=').ok_or_else(|| format!("= の無い行: {line}"))?;
        kinds.entry(name).or_default().insert(signed(&format!("0x{index}"))?, value_error(rest)?);
    }
    let screen = kinds.get("screen").ok_or("screen の行が無い")?;
    if kinds.get("memory") != Some(screen) {
        return Err("メモリの DC の値が画面の DC と違う".to_owned());
    }
    let mut caps = Vec::with_capacity(CAPS);
    for index in 0..CAPS {
        let index = i32::try_from(index).map_err(|error| error.to_string())?;
        let (value, error) = *screen.get(&index).ok_or_else(|| format!("番号 {index:#x} が無い"))?;
        if error != MARK {
            return Err(format!("番号 {index:#x} が最後のエラーを変える"));
        }
        caps.push(value);
    }
    for (index, seen) in screen {
        if usize::try_from(*index).is_ok_and(|index| index < CAPS) {
            continue;
        }
        if *seen != (0, MARK) {
            return Err(format!("範囲の外の番号 {index:#x} が 0 で最後のエラーを変えない、でない"));
        }
    }
    let mut invalid = Vec::new();
    for name in ["nodc", "null"] {
        let (value, error) = *kinds.get(name).and_then(|lines| lines.get(&0x0C)).ok_or_else(|| format!("{name} の行が無い"))?;
        if value != 0 {
            return Err(format!("{name} が 0 でない"));
        }
        invalid.push(error);
    }
    if invalid.first() != invalid.last() {
        return Err("DC でないハンドルと NULL の最後のエラーが違う".to_owned());
    }
    let error = invalid.first().ok_or("DC でないハンドルの行が無い")?;
    let mut out = String::new();
    out.item("Windows 実機で測った GetDeviceCaps の番号 0x00-0x7F の値 (guest/devcaps.golden から build.rs が作る。画面とメモリと", format_args!("/// ウィンドウの DC で同じ。guest/dibcaps.golden: どのビットマップを選んだメモリ DC も同じ)。"));
    out.line(format_args!("const DEVICE_CAPS: [i32; {CAPS}] = {caps:?};"));
    out.item("測った番号の範囲 (両端を含む)。表の外の番号は 0 を返し、最後のエラーを変えない。", format_args!("const MEASURED_CAPS: (i32, i32) = ({}, {});", SCANNED_CAPS.0, SCANNED_CAPS.1));
    out.item("DC でないハンドル (NULL を含む) の最後のエラー。", format_args!("const NOT_DC_ERROR: WinError = WinError::code::<{error:#x}>();"));
    Ok(out)
}

/// guest/palette.golden が出力先を埋める印 (書かれなかった所)。
const UNWRITTEN: u32 = 0xEEEE_EEEE;

/// guest/palette.golden から標準のパレットの項目 `DEFAULT_ENTRIES` を作る。項目の数が `default.count` と違うか、
/// 印の後に値があれば失敗。
pub fn default_palette(golden: &str) -> Result<String, String> {
    let count = golden.lines().find_map(|line| line.strip_prefix("default.count=")).ok_or("default.count の行が無い")?;
    let (count, error) = value_error(count)?;
    if error != MARK {
        return Err("標準のパレットの項目の数が最後のエラーを変える".to_owned());
    }
    let line = golden.lines().find_map(|line| line.strip_prefix("default: ")).ok_or("default: の行が無い")?;
    let mut entries = Vec::new();
    let mut ended = false;
    for word in line.split(' ') {
        let value = hex(word)?;
        if value == UNWRITTEN {
            ended = true;
        } else if ended {
            return Err(format!("書かれなかった印の後の値: {word}"));
        } else {
            entries.push(value);
        }
    }
    if !ended || usize::try_from(count).map_err(|error| error.to_string())? != entries.len() {
        return Err(format!("項目の数 {count} と読んだ項目 {} が違う", entries.len()));
    }
    Ok(sake_tablegen::u32_table("Windows 実機で測った標準のパレット (DEFAULT_PALETTE) の項目 (guest/palette.golden の `default:` の行から build.rs が作る)。", "DEFAULT_ENTRIES", &entries))
}

/// guest/stock.golden の一つの番号の節: 在るか、GetObjectType、GetObjectA の中身 (4 バイトずつ) と名前 (フォント)。
struct StockSection {
    present: bool,
    kind: u32,
    words: Vec<u32>,
    face: Option<String>,
}

/// `object: W0 W1 .. 0xeeeeeeee` の値 (書かれなかった印の前まで)。
fn written_words(text: &str) -> Result<Vec<u32>, String> {
    let mut words = Vec::new();
    for word in text.split(' ') {
        let value = hex(word)?;
        if value == UNWRITTEN {
            return Ok(words);
        }
        words.push(value);
    }
    Err(format!("書かれなかった印の無い行: {text}"))
}

/// guest/stock.golden の `stock.I:` の節を読む。
/// フォントの名前を 31 バイトに NUL で埋めた、バイト文字列の中身。
fn padded_face(face: &str) -> String {
    let mut bytes = face.as_bytes().to_vec();
    bytes.resize(32, 0);
    bytes.iter().flat_map(|byte| std::ascii::escape_default(*byte)).map(char::from).collect()
}

fn stock_sections(golden: &str) -> Result<BTreeMap<u32, StockSection>, String> {
    let mut sections: BTreeMap<u32, StockSection> = BTreeMap::new();
    let mut current = None;
    for line in golden.lines() {
        if let Some(index) = line.strip_prefix("stock.").and_then(|rest| rest.strip_suffix(':')) {
            let index = hex(index)?;
            sections.insert(index, StockSection { present: false, kind: 0, words: Vec::new(), face: None });
            current = Some(index);
            continue;
        }
        if !line.starts_with("  ") {
            current = None;
            continue;
        }
        let Some(section) = current.and_then(|index| sections.get_mut(&index)) else {
            continue;
        };
        let line = line.trim_start();
        if let Some(rest) = line.strip_prefix("present=") {
            let (value, error) = value_error(rest)?;
            if error != MARK {
                return Err(format!("GetStockObject が最後のエラーを変える: {line}"));
            }
            section.present = value != 0;
        } else if let Some(rest) = line.strip_prefix("type=") {
            section.kind = value_error(rest)?.0.cast_unsigned();
        } else if let Some(rest) = line.strip_prefix("object: ").filter(|_| section.kind != OBJ_PAL) {
            section.words = written_words(rest)?;
        } else if let Some(rest) = line.strip_prefix("font: ") {
            let (words, face) = rest.split_once(" face=").ok_or_else(|| format!("名前の無いフォントの行: {line}"))?;
            section.words = words.split(' ').map(hex).collect::<Result<_, _>>()?;
            section.face = Some(face.strip_suffix(" nul").ok_or_else(|| format!("NUL で終わらない名前: {line}"))?.to_owned());
        }
    }
    Ok(sections)
}

/// guest/stock.golden から標準のオブジェクトの表 (`stock_objects`)、NULL を返す番号 (`ABSENT_STOCK`)、既定の
/// ビットマップの BITMAP (`DEFAULT_BITMAP_OBJECT`) を作る。表の形に収まらない中身 (ハッチのブラシ、太さの y が 0 で
/// ないペン、ASCII でないフォントの名前、知らない種類) は失敗。
pub fn stock_objects(golden: &str) -> Result<String, String> {
    let sections = stock_sections(golden)?;
    let mut objects = Vec::new();
    let mut absent = Vec::new();
    let mut bitmap = None;
    for (index, section) in &sections {
        if !section.present {
            absent.push(format!("{index:#x}"));
            continue;
        }
        let object = match (section.kind, section.words.as_slice(), &section.face) {
            (OBJ_BRUSH, [0, color, 0], None) => format!("Object::Brush(Brush::Solid(ColorRef::new({color:#x})))"),
            (OBJ_BRUSH, [1, 0, 0], None) => "Object::Brush(Brush::Hollow)".to_owned(),
            (OBJ_PEN, [style, width, 0, color], None) => format!("Object::Pen(Pen {{ style: {style}, width: {width}, color: ColorRef::new({color:#x}), ext: false, user: sake_raster::gdi::styled::UserRuns::NONE }})"),
            (OBJ_FONT, [a, b, c, d, e, f, g], Some(face)) if face.is_ascii() && face.len() < 32 => font_object([*a, *b, *c, *d, *e, *f, *g], face),
            (OBJ_PAL, _, None) => "Object::Palette(palette::DEFAULT_ENTRIES.to_vec(), PaletteOrigin::Listed)".to_owned(),
            (OBJ_COLORSPACE, [], None) => "Object::ColorSpace(colorspace::ColorSpace::STANDARD, Life::Live)".to_owned(),
            (OBJ_BITMAP, words @ [_, _, _, _, _, _], None) => {
                bitmap = Some(format!("{words:?}"));
                "Object::Bitmap(Bitmap::Default, None)".to_owned()
            }
            (kind, words, face) => return Err(format!("番号 {index:#x} の表に収まらない中身: 種類 {kind} {words:x?} {face:?}")),
        };
        objects.push(format!("        ({index:#x}, {object}),"));
    }
    let bitmap = bitmap.ok_or("既定のビットマップの節が無い")?;
    let mut out = String::new();
    out.item("Windows 実機で測った標準のオブジェクトの番号と中身 (guest/stock.golden から build.rs が作る)。", format_args!("fn stock_objects() -> [(u32, Object); {}] {{\n    [", objects.len()));
    out.line(format_args!("{}\n    ]\n}}", objects.join("\n")));
    out.item("GetStockObject が NULL を返す (最後のエラーは変えない) と測った番号。", format_args!("const ABSENT_STOCK: [u32; {}] = [{}];", absent.len(), absent.join(", ")));
    out.item("既定のビットマップ (DEFAULT_BITMAP) の BITMAP の 6 語。", format_args!("pub const DEFAULT_BITMAP_OBJECT: [u32; 6] = {bitmap};"));
    Ok(out)
}

/// 論理フォントの頭の七語 `header` と名前 `face` の、標準のフォントの式。
fn font_object(header: [u32; 7], face: &str) -> String {
    let words = header.map(|word| format!("{word:#x}")).join(", ");
    format!("Object::Font(Box::new(Font::stock_font([{words}], *b\"{padded}\")), Life::Live)", padded = padded_face(face))
}

/// guest/stock.ja-golden から、日本語版 Windows (コードページ 932) の標準のフォントの表 (`japanese_stock_fonts`) を作る。
/// フォントでないオブジェクトは 1252 の表 ([`stock_objects`]) と同じ。
pub fn japanese_stock_fonts(golden: &str) -> Result<String, String> {
    let mut fonts = Vec::new();
    for (index, section) in &stock_sections(golden)? {
        if section.kind != OBJ_FONT || !section.present {
            continue;
        }
        match (section.words.as_slice(), &section.face) {
            (&[a, b, c, d, e, f, g], Some(face)) if face.is_ascii() && face.len() < 32 => fonts.push(format!("        ({index:#x}, {}),", font_object([a, b, c, d, e, f, g], face))),
            (words, face) => return Err(format!("番号 {index:#x} の表に収まらないフォント: {words:x?} {face:?}")),
        }
    }
    let mut out = String::new();
    out.item("日本語版 Windows で測った標準のフォントの番号と中身 (guest/stock.ja-golden から build.rs が作る)。", format_args!("fn japanese_stock_fonts() -> [(u32, Object); {}] {{\n    [", fonts.len()));
    out.line(format_args!("{}\n    ]\n}}", fonts.join("\n")));
    Ok(out)
}

/// GetObjectType の種類 (OBJ_PEN・OBJ_BRUSH・OBJ_PAL・OBJ_FONT・OBJ_BITMAP・OBJ_COLORSPACE)。
const OBJ_PEN: u32 = 1;
const OBJ_BRUSH: u32 = 2;
const OBJ_PAL: u32 = 5;
const OBJ_FONT: u32 = 6;
const OBJ_BITMAP: u32 = 7;
const OBJ_COLORSPACE: u32 = 14;

