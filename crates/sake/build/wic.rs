//! Windows 実機の出力から、windowscodecs の部品の表 (`OUT_DIR/wic_table.rs`) を作る。
//!
//! - guest/wicinfo.golden (書き方は guest/wicinfo.c): 画素の形式ごとの、部品の情報の全てのメソッドの答え。形式ごとに違うものだけを表に入れ、
//!   どの形式でも同じと決めた答えは、表を作るときに確かめる。
//! - guest/wiccomponents.golden (書き方は guest/wiccomponents.c): 登録された全ての部品の種類と CLSID、入れ物とメタデータの形式の短い名前、
//!   XMP の名前空間の短い名前。

use std::collections::BTreeMap;

use crate::emit::table;
use crate::indexed::hex;

/// 画素の形式の部品の種類 (WICPixelFormat)。
const PIXEL_FORMAT: u32 = 0x20;
/// どの形式でも同じ答え (見出しと、続く行)。
const COMMON: [(&str, &str); 5] = [
    ("  type=0x00000000", "    is=0x00000020"),
    ("  signing=0x00000000", "    is=0x00000001"),
    ("  vendor=0x00000000", "    is=ca49e7f0efed8945a73aee0e626a2a2b"),
    ("  version=0x00000000", "    count=0x00000000"),
    ("  spec=0x00000000", "    count=0x00000000"),
];
/// 作者の名前の UTF-16 (大きい桁のバイトが先)。
const AUTHOR: &str = "    text=004d006900630072006f0073006f00660074";

/// GUID のバイト列 `text` (16 進) の、Rust の配列。
///
/// # 契約
/// - 拒む: 16 バイトの 16 進でなければ `Err`
/// - 後: バイトの順の配列の字句
fn guid(text: &str) -> Result<String, String> {
    let bytes = raw(text)?;
    if bytes.len() == 16 { Ok(array(&bytes)) } else { Err(format!("GUID でない: {text}")) }
}

/// 16 進の並び `text` のバイト列。
///
/// # 契約
/// - 拒む: 桁が偶数でないか、16 進でなければ `Err`
/// - 後: 二桁ずつのバイト
fn raw(text: &str) -> Result<Vec<u8>, String> {
    let digits: Vec<char> = text.chars().collect();
    digits.chunks(2).map(|pair| u8::from_str_radix(&pair.iter().collect::<String>(), 16).map_err(|error| format!("{text}: {error}"))).collect()
}

/// # 契約
/// - 後: バイト列の Rust の配列の字句
fn array(bytes: &[u8]) -> String {
    format!("[{}]", bytes.iter().map(|byte| format!("{byte:#04x}")).collect::<Vec<String>>().join(", "))
}

/// 一つの形式の行から、値の行 `name` に続く行の `=` の右。
///
/// # 契約
/// - 拒む: 値の行か続く行が無ければ `Err`
/// - 後: 初めて出る値
fn after<'g>(lines: &[&'g str], name: &str) -> Result<&'g str, String> {
    let at = lines.iter().position(|line| *line == name).ok_or_else(|| format!("{name} の行が無い"))?;
    lines.get(at.saturating_add(1)).and_then(|line| line.split_once('=')).map(|(_, value)| value).ok_or_else(|| format!("{name} の値が無い"))
}

/// 一つの形式の `Info` の Rust。
///
/// # 契約
/// - 拒む: どの形式でも同じはずの答えが違うか、行が欠けていれば `Err`
/// - 後: 名前・ビット数・色の数だけの覆い・透過・数の種類・色の文脈の有無
fn info(id: &str, lines: &[&str]) -> Result<String, String> {
    for (head, value) in COMMON {
        let at = lines.iter().position(|line| *line == head).ok_or_else(|| format!("{id}: {head} が無い"))?;
        if lines.get(at.saturating_add(1)) != Some(&value) {
            return Err(format!("{id}: {head} の答えが {value} でない"));
        }
    }
    if !lines.contains(&AUTHOR) || after(lines, "  clsid=0x00000000")? != id || after(lines, "  format=0x00000000")? != id {
        return Err(format!("{id}: 作者か CLSID か形式が違う"));
    }
    let name = lines.iter().filter_map(|line| line.strip_prefix("    text=")).nth(1).ok_or_else(|| format!("{id}: 名前が無い"))?;
    let mut spelled = Vec::new();
    for unit in raw(name)?.chunks(2) {
        // 名前は全て ASCII。記録は単位の上のバイトから書く。
        let &[0, low @ 0x20..0x7f] = unit else { return Err(format!("{id}: 名前に ASCII でない字がある")) };
        spelled.push(low);
    }
    let name = String::from_utf8(spelled).map_err(|error| format!("{id}: {error}"))?;
    let bits = hex(after(lines, "  bits=0x00000000")?)?;
    let channels = hex(after(lines, "  channels=0x00000000")?)?;
    let bytes = usize::try_from(bits.div_ceil(8)).map_err(|error| error.to_string())?;
    let mut masks = Vec::new();
    for channel in 0..channels {
        let head = format!("  mask={channel:#010x}");
        let at = lines.iter().position(|line| *line == head).ok_or_else(|| format!("{id}: {head} が無い"))?;
        let part = lines.get(at..at.saturating_add(6)).ok_or_else(|| format!("{id}: {head} が短い"))?;
        let [_, "    size=0x00000000", size, "    mask=0x00000000", again, mask] = part else { return Err(format!("{id}: {head} の書き方が違う")) };
        let size = size.trim().strip_prefix("is=").ok_or("覆いの大きさ")?;
        if hex(size)? != bits.div_ceil(8) || again.trim().strip_prefix("size=") != Some(size) {
            return Err(format!("{id}: 覆いの大きさ {size} がビット数 {bits} と合わない"));
        }
        let mask = raw(mask.trim().strip_prefix("is=").ok_or("覆い")?)?;
        masks.push(format!("&{}", array(mask.get(..bytes).ok_or("覆いが短い")?)));
    }
    let profiled = !lines.iter().any(|line| line.starts_with("  context=0x88982f81"));
    let clear = hex(after(lines, "  clear=0x00000000")?)? != 0;
    let numeric = hex(after(lines, "  numeric=0x00000000")?)?;
    Ok(format!("Info {{ guid: {}, name: {name:?}, bits: {bits}, masks: &[{}], clear: {clear}, numeric: {numeric}, profiled: {profiled} }}", guid(id)?, masks.join(", ")))
}

/// guest/wicinfo.golden の、GUID (16 進) ごとの行。二度出る GUID は初めの行。
///
/// # 契約
/// - 後: `guid=` の行から次の字下げの無い行まで
fn sections(golden: &str) -> BTreeMap<&str, Vec<&str>> {
    let mut found: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut current = None;
    for line in golden.lines() {
        if let Some(id) = line.strip_prefix("guid=") {
            current = (!found.contains_key(id)).then_some(id);
        } else if !line.starts_with(' ') {
            current = None;
        }
        if let Some(id) = current {
            found.entry(id).or_default().push(line);
        }
    }
    found
}

/// 二つの golden から表を作る。
///
/// # 契約
/// - 拒む: 書き方の違う行と、登録された画素の形式と情報のある形式の食い違いなら `Err`
/// - 後: `INFOS`・`OTHERS`・`NAMES`・`SCHEMAS` の Rust のソース
pub fn components(infos: &str, listed: &str) -> Result<String, String> {
    let sections = sections(infos);
    let mut formats = Vec::new();
    let mut others = BTreeMap::new();
    let mut names = BTreeMap::new();
    let mut schemas = BTreeMap::new();
    let mut kind = 0;
    let lines: Vec<&str> = listed.lines().collect();
    for (at, line) in lines.iter().enumerate() {
        let next = |by: usize| lines.get(at.saturating_add(by)).copied().unwrap_or_default();
        if let Some(value) = line.strip_prefix("types=") {
            kind = hex(value)?;
        } else if let Some(id) = line.strip_prefix("  clsid=") {
            if kind != PIXEL_FORMAT {
                others.insert(id, guid(id)?);
            } else if !formats.contains(&id) {
                formats.push(id);
            }
        } else if let Some(id) = line.strip_prefix("      guid=") {
            if next(1) == "      name=0x00000000" {
                names.insert(id, format!("({}, {:?})", guid(id)?, next(2).trim()));
            }
        } else if let Some(space) = line.strip_prefix("schema ") {
            if next(1) != "  name=0x00000000" {
                return Err(format!("名前の無い名前空間 {space}"));
            }
            schemas.insert(space, format!("({space:?}, {:?})", next(2).trim()));
        }
    }
    formats.sort_unstable();
    let mut known = Vec::new();
    for (id, lines) in &sections {
        if lines.contains(&"  info=0x00000000") {
            known.push(*id);
        }
    }
    if known != formats {
        return Err(format!("情報のある形式 {} 個と、登録された形式 {} 個が違う", known.len(), formats.len()));
    }
    let mut listed = Vec::new();
    for id in known {
        listed.push(info(id, sections.get(id).ok_or("形式の行")?)?);
    }
    let mut out = table("登録された画素の形式の情報 (GUID の 16 進の昇順)。", "static INFOS", "Info", &listed);
    for (doc, head, kind, rows) in [
        ("画素の形式でない、登録された部品の CLSID (16 進の昇順)。", "pub(super) static OTHERS", "[u8; 16]", others),
        ("入れ物とメタデータの形式の GUID と短い名前 (GUID の 16 進の昇順)。", "pub(super) static NAMES", "([u8; 16], &str)", names),
        ("XMP の名前空間とその短い名前 (名前空間の昇順)。", "pub(super) static SCHEMAS", "(&str, &str)", schemas),
    ] {
        out.push_str(&table(doc, head, kind, &rows.into_values().collect::<Vec<String>>()));
    }
    Ok(out)
}
