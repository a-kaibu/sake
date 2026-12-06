//! Windows 実機で測ったミキサー (guest/mixer.golden) から、sake の表 (`OUT_DIR/mixer_table.rs`) を作る。
//! 表の形は crates/sake/src/win/winmm/mixer.rs の `Caps`・`Line`・`Control` と同じ。
//!
//! guest/mixer.golden の行:
//! - `caps=... ids=... version=... pname="..." support=... destinations=...`: MIXERCAPSA。
//! - `  line words=...` (行き先) と `    line words=...` (源): MIXERLINEA の数の欄 10 語、短い名前、名前、Target の 4 語と szPname。
//! - その後の `      control words=...`: その線の MIXERCONTROLA (数の欄 5 語、短い名前、名前、Bounds 6 語、Metrics 6 語)。
//! - その次の `      details=0x00000000 value=...`: そのコントロールの初めの値。
//!
//! 名前の後の `rest=` は 0 の後ろの残りのバイト。ゲストは入れ物を 0xCC で埋めてから呼ぶので、全て 0xCC (Windows は書かない) で
//! なければビルドを失敗させる。表せない文字 (`?`) の名前もビルドを失敗させる。

use std::fmt::Write as _;

use crate::menu::field as words;
use crate::oem::word;

/// `N` 語の欄。
fn fixed<const N: usize>(line: &str, name: &str) -> Result<[u32; N], String> {
    let found = words(line, name)?;
    <[u32; N]>::try_from(found.as_slice()).map_err(|_| format!("{name}= が {N} 語でない: {line}"))
}

/// 行の `name="..."` の文字列と、その後ろの `rest=` の残り (`room` バイトの欄)。
/// 残りが全て 0xCC (Windows が書かない) であることを確かめる。
fn text(line: &str, name: &str, room: usize) -> Result<String, String> {
    let start = line.find(&format!(" {name}=\"")).ok_or_else(|| format!("{name}=\" が無い: {line}"))?;
    let rest = line.get(start.saturating_add(name.len()).saturating_add(3)..).unwrap_or("");
    let (value, after) = rest.split_once('"').ok_or_else(|| format!("{name} の文字列が閉じていない: {line}"))?;
    if value.contains('?') || !value.is_ascii() || value.len() >= room {
        return Err(format!("{name} が表せない文字か長すぎる: {line}"));
    }
    let tail = after.strip_prefix(" rest=").ok_or_else(|| format!("{name} の rest= が無い: {line}"))?;
    let tail = tail.split(' ').next().unwrap_or("");
    let expected = room.saturating_sub(value.len()).saturating_sub(1);
    if expected == 0 {
        if tail != "none" {
            return Err(format!("{name} の残りが none でない: {line}"));
        }
        return Ok(value.to_owned());
    }
    let (byte, count) = tail.split_once("x0x").map(|(byte, count)| (byte.to_owned(), format!("0x{count}"))).ok_or_else(|| format!("{name} の残りが同じバイトでない: {line}"))?;
    if word(&byte)? != 0xCC || usize::try_from(word(&count)?).map_err(|error| error.to_string())? != expected {
        return Err(format!("{name} の 0 の後ろを Windows が書いている: {line}"));
    }
    Ok(value.to_owned())
}

/// 語の並びを Rust の配列の式にする。
fn array(values: &[u32]) -> String {
    let inner: Vec<String> = values.iter().map(|value| format!("0x{value:08X}")).collect();
    format!("[{}]", inner.join(", "))
}

/// guest/mixer.golden から `MIXER_CAPS` と `MIXER_LINES` を作る。
pub fn generate(golden: &str) -> Result<String, String> {
    let mut caps = None;
    let mut lines: Vec<String> = Vec::new();
    let mut controls: Vec<String> = Vec::new();
    let mut pending: Option<String> = None;
    let mut line_head: Option<String> = None;
    let flush = |head: &mut Option<String>, controls: &mut Vec<String>, lines: &mut Vec<String>| {
        if let Some(head) = head.take() {
            lines.push(format!("{head} controls: &[{}] }}", controls.join(", ")));
            controls.clear();
        }
    };
    for line in golden.lines() {
        if line.starts_with("caps=0x00000000 ") {
            let [ids] = fixed::<1>(line, "ids")?;
            let [version] = fixed::<1>(line, "version")?;
            let [support] = fixed::<1>(line, "support")?;
            let [destinations] = fixed::<1>(line, "destinations")?;
            let start = line.find(" pname=\"").ok_or_else(|| format!("pname が無い: {line}"))?;
            let rest = line.get(start.saturating_add(8)..).unwrap_or("");
            let (pname, _) = rest.split_once('"').ok_or_else(|| format!("pname が閉じていない: {line}"))?;
            if pname.contains('?') || !pname.is_ascii() || pname.len() >= 32 {
                return Err(format!("pname が表せない文字か長すぎる: {line}"));
            }
            caps = Some(format!("Caps {{ ids: 0x{ids:08X}, version: 0x{version:08X}, pname: b{pname:?}, support: 0x{support:08X}, destinations: 0x{destinations:08X} }}"));
        } else if line.starts_with("  line words=") || line.starts_with("    line words=") {
            flush(&mut line_head, &mut controls, &mut lines);
            let numbers = fixed::<10>(line, "words")?;
            let target = fixed::<4>(line, "target")?;
            line_head = Some(format!(
                "Line {{ words: {}, short: b{:?}, name: b{:?}, target: {}, pname: b{:?},",
                array(&numbers),
                text(line, "short", 16)?,
                text(line, "name", 64)?,
                array(&target),
                text(line, "pname", 32)?
            ));
        } else if line.starts_with("      control words=") {
            if pending.is_some() {
                return Err(format!("値の無いコントロールの後のコントロール: {line}"));
            }
            let numbers = fixed::<5>(line, "words")?;
            let bounds = fixed::<6>(line, "bounds")?;
            let metrics = fixed::<6>(line, "metrics")?;
            pending = Some(format!(
                "Control {{ words: {}, short: b{:?}, name: b{:?}, bounds: {}, metrics: {},",
                array(&numbers),
                text(line, "short", 16)?,
                text(line, "name", 64)?,
                array(&bounds),
                array(&metrics)
            ));
        } else if line.starts_with("      details=0x00000000 ") {
            let head = pending.take().ok_or_else(|| format!("コントロールの無い値: {line}"))?;
            let [value] = fixed::<1>(line, "value")?;
            controls.push(format!("{head} value: 0x{value:08X} }}"));
        }
    }
    flush(&mut line_head, &mut controls, &mut lines);
    if pending.is_some() {
        return Err("値の無いコントロールで終わる".to_owned());
    }
    let caps = caps.ok_or("caps= の行が無い")?;
    if lines.is_empty() {
        return Err("線が無い".to_owned());
    }
    let mut out = String::new();
    writeln!(out, "/// Windows 実機の MIXERCAPSA (guest/mixer.golden の caps)。").map_err(|error| error.to_string())?;
    writeln!(out, "static MIXER_CAPS: Caps = {caps};").map_err(|error| error.to_string())?;
    writeln!(out, "/// Windows 実機の線とそのコントロール (guest/mixer.golden の line・control・details)。").map_err(|error| error.to_string())?;
    writeln!(out, "static MIXER_LINES: [Line; {}] = [{}];", lines.len(), lines.join(", ")).map_err(|error| error.to_string())?;
    Ok(out)
}
