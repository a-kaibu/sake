//! 文字の用字系の表 (crates/sake-dwrite-core/src/scripts.rs) を、Unicode の Scripts.txt (guest/ucd/Scripts.txt) から作る。

use crate::ucd;

/// 用字系の番号のビットの数。上に範囲の初めの文字が入る (crates/sake-dwrite-core/src/scripts.rs の `SCRIPT_BITS`)。
const SCRIPT_BITS: u32 = 8;
/// 用字系の決まらない文字の番号: どの用字系とも使う文字 (Common)、前の文字に従う文字 (Inherited)、表に無い文字。
const OPEN: u32 = 0;

/// Scripts.txt の中身 `source` の表: 隙間の無い範囲の、初めの文字の下に用字系の番号を置いた 4 バイトずつの語 (little endian)。
///
/// # Errors
/// [`ucd::ranges`] の読めない行か、範囲が重なるか、用字系が番号に収まらない。
pub fn generate(source: &str) -> Result<Vec<u8>, String> {
    let (mut names, mut ranges): (Vec<&str>, Vec<(u32, u32, u32)>) = (vec!["Common"], Vec::new());
    for (first, last, name) in ucd::ranges(source)? {
        let name = if name == "Inherited" { "Common" } else { name };
        let place = names.iter().position(|known| *known == name).unwrap_or(names.len());
        if place == names.len() {
            names.push(name);
        }
        ranges.push((first, last, u32::try_from(place).map_err(|error| error.to_string())?));
    }
    if names.len() > 1 << SCRIPT_BITS {
        return Err(format!("用字系が多い: {}", names.len()));
    }
    ranges.sort_unstable();
    let (mut words, mut next) = (vec![OPEN], 0_u32);
    let mut now = OPEN;
    for (first, last, number) in ranges {
        if first < next {
            return Err(format!("範囲が重なる: {first:x}"));
        }
        if first > next && now != OPEN {
            words.push(next << SCRIPT_BITS);
            now = OPEN;
        }
        if number != now {
            words.push(first << SCRIPT_BITS | number);
            now = number;
        }
        next = last.saturating_add(1);
    }
    if now != OPEN {
        words.push(next << SCRIPT_BITS);
    }
    Ok(words.iter().flat_map(|word| word.to_le_bytes()).collect())
}
