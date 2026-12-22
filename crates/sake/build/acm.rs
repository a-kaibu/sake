//! Windows 実機で測った音の圧縮の駆動部 (guest/dxsound.golden) から、sake の表 (`OUT_DIR/acm_table.rs`) を作る。
//! 表の形は crates/sake/src/win/msacm32/driver.rs の `AcmDriver` と同じ。
//!
//! guest/dxsound.golden の行:
//! - `version=V error=..`: acmGetVersion。
//! - ` details=0x00000000 ..` の次の `  W0,..,W9`: ACMDRIVERDETAILSA の初めの十語 (W9 は hicon が 0 でないか) と、
//!   `  short=`・`  long=`・`  copyright=`・`  licensing=`・`  features=` の文字列 (ASCII の外は `\xNN`)。
//! - `  tag 0x00000000 E I,T,B,S,C NAME`: その駆動部の I 番目の形式。

use crate::emit::{Lines, table};
use crate::indexed::hex;

/// 測った文字列のバイト。
fn bytes(text: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("\\x") {
        out.extend(before.as_bytes());
        let (digits, left) = after.split_at_checked(2).ok_or_else(|| format!("短い \\x: {text}"))?;
        out.push(u8::from_str_radix(digits, 16).map_err(|error| format!("{text}: {error}"))?);
        rest = left;
    }
    out.extend(rest.as_bytes());
    Ok(out)
}

/// `,` で区切った 16 進の語。
fn commas(text: &str) -> Result<Vec<u32>, String> {
    text.split(',').map(hex).collect()
}

/// guest/dxsound.golden (`golden`) から表を作る。
///
/// # 契約
/// - 拒む: 欠けた行、数の違う語か形式、書き方の違う行なら `Err`
/// - 後: `VERSION` と `DRIVERS` の Rust のソース
pub fn generate(golden: &str) -> Result<String, String> {
    let version = golden.lines().find_map(|line| line.strip_prefix("version=")).and_then(|rest| rest.split(' ').next()).ok_or("version の行が無い")?;
    let mut lines = golden.lines();
    let mut drivers = Vec::new();
    while lines.by_ref().any(|line| line.starts_with(" details=0x00000000 ")) {
        let words = commas(lines.next().unwrap_or("").trim_start())?;
        let (Some(0x398), Some(icon), Some(inner)) = (words.first(), words.last(), words.get(1..words.len().saturating_sub(1))) else {
            return Err(format!("ACMDRIVERDETAILSA の初めの語が違う: {words:x?}"));
        };
        let mut texts = Vec::new();
        for name in ["short", "long", "copyright", "licensing", "features"] {
            let line = lines.next().unwrap_or("");
            let text = line.strip_prefix(&format!("  {name}=")).ok_or_else(|| format!("{name} の行でない: {line}"))?;
            texts.push(format!("&{:?}", bytes(text)?));
        }
        let mut tags = Vec::new();
        for line in lines.by_ref().skip_while(|line| !line.starts_with("  tag ")) {
            if !line.starts_with("  tag 0x00000000 ") {
                break;
            }
            let mut fields = line.trim_start().splitn(5, ' ').skip(3);
            let (numbers, name) = fields.next().zip(fields.next()).ok_or_else(|| format!("短い tag の行: {line}"))?;
            let [index, a, b, c, d] = commas(numbers)?.try_into().map(|five: [u32; 5]| five).map_err(|_| format!("五語でない tag の行: {line}"))?;
            if usize::try_from(index) != Ok(tags.len()) {
                return Err(format!("番号の順でない tag の行: {line}"));
            }
            tags.push(format!("({:?}, &{:?})", [a, b, c, d], bytes(name)?));
        }
        if inner.len() != 8 || inner.get(6).map(|count| usize::try_from(*count)) != Some(Ok(tags.len())) {
            return Err(format!("形式の数が cFormatTags と違う: {inner:x?} {tags:?}"));
        }
        drivers.push(format!("AcmDriver {{ words: {inner:?}, icon: {}, texts: [{}], tags: &[{}] }}", *icon != 0, texts.join(", "), tags.join(", ")));
    }
    if drivers.is_empty() {
        return Err("駆動部の行が無い".to_owned());
    }
    let mut out = String::new();
    out.item("acmGetVersion の答え。", format_args!("const VERSION: u32 = {:#x};", hex(version)?));
    out.put(format_args!("{}", table("列挙の順の駆動部 (guest/dxsound.golden から build.rs が作る)。", "static DRIVERS", "AcmDriver", &drivers)));
    Ok(out)
}
