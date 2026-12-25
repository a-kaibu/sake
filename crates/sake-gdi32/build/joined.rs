//! 重なる字の、三色 (ClearType) の濃さの組の表。
//!
//! 一画素の赤・緑・青の濃さは、横に並ぶ 10 の標本のうち、2 つずつずれた 6 つの標本の窓に入る灯りの数なので、作れる組は 115 通りしかない。
//! 二つの字の濃さを色ごとに足して 6 で止めた組が作れなければ、Windows は、色ごとの差の 2 乗の和が最も小さい組 (同じなら辞書の順で先) を
//! 描く (2026-12-22 に windows-2025 で、字を 1/6 画素の刻みで重ねた 21,195 画素の全てが一致)。

use std::collections::BTreeSet;

use sake_tablegen::Lines;

/// 一画素の三つの窓が覆う標本の数。
const SAMPLES: u32 = 10;
/// 濃さの最大。
const FULL: u8 = 6;

/// 灯る標本の組 `lit` (下の位から左の標本) の、三つの窓の灯りの数。
fn windows(lit: u32) -> Result<[u8; 3], String> {
    let mut levels = [0; 3];
    for (level, shift) in levels.iter_mut().zip([0, 2, 4]) {
        *level = u8::try_from((lit >> shift & 0x3f).count_ones()).map_err(|error| error.to_string())?;
    }
    Ok(levels)
}

/// 表の Rust の文章。
pub fn generate() -> Result<String, String> {
    let made = (0..1 << SAMPLES).map(windows).collect::<Result<BTreeSet<[u8; 3]>, String>>()?;
    if made.len() != 115 {
        return Err(format!("作れる組が 115 通りでない: {}", made.len()));
    }
    let far = |one: &[u8; 3], other: &[u8; 3]| one.iter().zip(other).map(|(one, other)| u32::from(one.abs_diff(*other)).pow(2)).sum::<u32>();
    let mut rows = Vec::new();
    for red in 0..=FULL {
        for green in 0..=FULL {
            for blue in 0..=FULL {
                let sum = [red, green, blue];
                // min_by_key は、同じ値なら辞書の順で先の組を選ぶ。
                rows.push(*made.iter().min_by_key(|levels| far(levels, &sum)).ok_or("組が無い")?);
            }
        }
    }
    let mut table = String::new();
    table.item("足して 6 で止めた赤・緑・青の濃さの組 (七進の三桁の番号) の、描く濃さの組。", format_args!("static JOINED: [[u8; 3]; {}] = {rows:?};", rows.len()));
    Ok(table)
}
