//! 一時ファイルの名前 (GetTempFileName) の組み立てと番号。

use crate::files::name::{BACKSLASH, separator};

/// 一時ファイルの拡張子 (`.tmp`)。
const EXTENSION: [u16; 4] = [0x2E, 0x74, 0x6D, 0x70];
/// 接頭辞から使う文字の数。
const PREFIX_CHARS: usize = 3;

/// ディレクトリの名前 `dir`、接頭辞 `prefix` (先頭の 3 文字を使う)、番号 `number` の一時ファイルの名前。
///
/// # 契約
/// - 後: `dir`、区切りで終わらなければ `\`、`prefix` の先頭の 3 単位、`number` の 16 進の大文字 (0 を詰めない)、`.tmp` を並べたもの @kani(temp_name_shape)
///
/// 篩型で絞らない: 名前はどの長さでも (並べるだけ)
#[must_use]
pub fn temp_name(dir: &[u16], prefix: &[u16], number: u16) -> Vec<u16> {
    let mut name = dir.to_vec();
    if !dir.last().is_some_and(|unit| separator(*unit)) {
        name.push(BACKSLASH);
    }
    name.extend(prefix.iter().take(PREFIX_CHARS));
    let hex = [12u32, 8, 4, 0].map(|shift| {
        let digit = number.wrapping_shr(shift) & 0xF;
        if digit < 10 { digit.wrapping_add(0x30) } else { digit.wrapping_add(0x37) }
    });
    let digits: &[u16] = match number {
        0..=0xF => &hex[3..],
        0x10..=0xFF => &hex[2..],
        0x100..=0xFFF => &hex[1..],
        _ => &hex,
    };
    name.extend_from_slice(digits);
    name.extend_from_slice(&EXTENSION);
    name
}

/// 番号 0 のときの最初の番号 (GetTickCount の下位 16 ビット)。
#[must_use]
pub const fn first_number(millis: u64) -> u16 {
    let [low, high, ..] = millis.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 番号 0 の探し方で使う番号: 0 は関数の失敗を表す答えなので、0 なら 1 にする (Windows の GetTempFileName の約束: 成功は
/// 使った番号を返し、失敗は 0 を返す)。
///
/// # 契約
/// - 後: `number` が 0 なら 1、他はそのまま @kani(temp_name_shape)
///
/// 篩型で絞らない: 番号はどの値でも (0 だけを避ける)
#[flux_rs::sig(fn(u16) -> u16{v: v != 0})]
#[must_use]
pub const fn usable_number(number: u16) -> u16 {
    if number == 0 { 1 } else { number }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
