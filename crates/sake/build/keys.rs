//! Windows 実機で測った米国の配列 (guest/keynames.golden) から、sake の表 (`OUT_DIR/keys_table.rs`) を作る。
//! 表の形は crates/sake/src/win/user32/layout.rs と同じ。
//!
//! guest/keynames.golden の行 (書き方は guest/keynames.c):
//! - `map.<種類>=符号:答え ...`: MapVirtualKeyExW の 0 でない答え。表にするのは 3 (走査コードから仮想キー) と 4
//!   (仮想キーから前置きつきの走査コード) で、0 (前置きの無い走査コード) が 4 の下位のバイトと、1 (左右を区別しない
//!   仮想キー) が 3 の左右をまとめたものと違えば、ビルドを失敗させる。
//! - `scan.w=字:答え ...`: VkKeyScanW の 0xFFFF でない答え。
//! - `name.<ビット>.<走査コード>=名前 length=..`: GetKeyNameTextA の名前 (ビットは 1 拡張キー・2 左右を区別しない印)。

use crate::emit::{Lines, table};
use crate::indexed::hex;

/// 前置き E1 の走査コード (Pause) の上位のバイト。種類 0 の答えは 0。
const PAUSE_PREFIX: u8 = 0xE1;

/// 16 進の 16 ビット (前置き無し)。
fn unit(text: &str) -> Result<u16, String> {
    u16::from_str_radix(text, 16).map_err(|error| format!("{text}: {error}"))
}

/// `prefix` の行の「符号:答え」の組 (符号の順)。
fn pairs(golden: &str, prefix: &str) -> Result<Vec<(u16, u16)>, String> {
    let line = golden.lines().find_map(|line| line.strip_prefix(prefix)).ok_or_else(|| format!("{prefix} の行が無い"))?;
    let mut found: Vec<(u16, u16)> = Vec::new();
    for pair in line.split_whitespace() {
        let (code, value) = pair.split_once(':').ok_or_else(|| format!(": の無い組: {pair}"))?;
        let (code, value) = (unit(code)?, unit(value)?);
        if found.last().is_some_and(|&(last, _)| last >= code) {
            return Err(format!("{prefix} の符号の順でない: {pair}"));
        }
        found.push((code, value));
    }
    Ok(found)
}

/// 左右を区別する仮想キーの、左右を区別しない仮想キー。
const fn generic(vk: u16) -> u16 {
    match vk {
        0xA0 | 0xA1 => 0x10,
        0xA2 | 0xA3 => 0x11,
        0xA4 | 0xA5 => 0x12,
        _ => vk,
    }
}

/// 種類 4 の答えの、種類 0 の答え。
fn unprefixed(scan: u16) -> u16 {
    let [low, prefix] = scan.to_le_bytes();
    if prefix == PAUSE_PREFIX { 0 } else { u16::from(low) }
}

/// 対の表の Rust。
fn pair_table(doc: &str, name: &str, pairs: &[(u16, u16)]) -> String {
    let items: Vec<String> = pairs.iter().map(|(code, value)| format!("({code:#06x}, {value:#06x})")).collect();
    table(doc, &format!("static {name}"), "(u16, u16)", &items)
}

/// GetKeyNameTextA の名前の表 (拡張キーの印を 0x100 とした走査コードの順)。
fn names(golden: &str) -> Result<String, String> {
    let mut items = Vec::new();
    for (bits, extended) in [("name.0.", 0u16), ("name.1.", 0x100)] {
        for line in golden.lines().filter_map(|line| line.strip_prefix(bits)) {
            let (scan, rest) = line.split_once('=').ok_or_else(|| format!("= の無い名前の行: {line}"))?;
            let (name, length) = rest.split_once(" length=").ok_or_else(|| format!("length= の無い名前の行: {line}"))?;
            let length = length.split(' ').next().map(hex).ok_or_else(|| format!("長さの無い名前の行: {line}"))??;
            if u32::try_from(name.len()) != Ok(length) || !name.is_ascii() {
                return Err(format!("名前の長さが違う: {line}"));
            }
            items.push(format!("({:#06x}, {:?})", unit(scan)? | extended, name));
        }
    }
    Ok(table("GetKeyNameText の名前 (拡張キーは 0x100 を足した走査コードの順)。", "static KEY_NAMES", "(u16, &str)", &items))
}

/// guest/keynames.golden から `SCAN_KEYS`・`KEY_SCANS`・`CHAR_KEYS`・`KEY_NAMES` を作る。
///
/// # 契約
/// - 拒む: 欠けた行、順でない符号、種類の間で食い違う答え、長さの違う名前なら `Err`
/// - 後: 四つの表の Rust のソース
pub fn generate(golden: &str) -> Result<String, String> {
    let [plain, generics, sided, prefixed] = ["map.0=", "map.1=", "map.3=", "map.4="].map(|prefix| pairs(golden, prefix));
    let (plain, generics, sided, prefixed) = (plain?, generics?, sided?, prefixed?);
    let derived: Vec<(u16, u16)> = prefixed.iter().map(|&(vk, scan)| (vk, unprefixed(scan))).filter(|&(_, scan)| scan != 0).collect();
    if derived != plain {
        return Err("種類 0 の答えが種類 4 の答えの下位のバイトと違う".to_owned());
    }
    let derived: Vec<(u16, u16)> = sided.iter().map(|&(scan, vk)| (scan, generic(vk))).collect();
    if derived != generics {
        return Err("種類 1 の答えが種類 3 の答えの左右をまとめたものと違う".to_owned());
    }
    let mut out = String::new();
    out.push_str(&pair_table("走査コードの、左右を区別する仮想キー (前置きつきの走査コードの順)。", "SCAN_KEYS", &sided));
    out.push_str(&pair_table("仮想キーの、前置きつきの走査コード (仮想キーの順)。", "KEY_SCANS", &prefixed));
    out.push_str(&pair_table("字の、打つ仮想キー (下位のバイト) と修飾 (上位のバイト。1 Shift・2 Ctrl) (字の順)。", "CHAR_KEYS", &pairs(golden, "scan.w=")?));
    out.put(format_args!("{}", names(golden)?));
    Ok(out)
}
