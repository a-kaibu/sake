//! DrawTextW が制御文字に付ける幅。
//!
//! 808 の日本語版 Windows (guest/wiztext.ja-golden) で、書体と大きさごとに 1 から 0x1F と 0x7F を一文字ずつ測った。幅の表
//! (`OUT_DIR/control_table.rs`) は build.rs が作る。DrawTextW ではタブと CR と LF は文字ではなく位置と行を変える。GetTextExtentPoint32W では
//! 幅が無い (guest/wraptext.ja-golden の lines と tabs、普通の太さの 12 と太字の 16)。

include!(concat!(env!("OUT_DIR"), "/control_table.rs"));

/// 制御文字 `unit` の、[`CONTROL_ADVANCES`] の幅の並びでの番号。
///
/// # 契約
/// - 拒む: NUL・タブ・CR・LF と、制御文字 (1 から 0x1F と 0x7F) でない文字は `None`
/// - 後: 0x7F は 32、他は文字の番号 @kani(gdi_control_slot)
///
/// 篩型で絞らない: 文字はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u16) -> Option<u8>)]
const fn slot(unit: u16) -> Option<u8> {
    match unit {
        0x7F => Some(32),
        0x01..=0x08 | 0x0B | 0x0C | 0x0E..=0x1F => {
            let [low, _] = unit.to_le_bytes();
            Some(low)
        }
        _ => None,
    }
}

/// 大きさ `ppem` と合成の太字 `bold` の書体で、GetTextExtentPoint32W の文字 `unit` が幅の無いタブ・CR・LF か。
///
/// # 契約
/// - 後: 測った普通の太さの 12 と太字の 16 の、タブ・CR・LF なら真 @kani(gdi_control_flat) @test(sake::wizard wraptext_matches_japanese_windows)
///
/// 篩型で絞らない: 大きさと文字はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, bool, u16) -> bool)]
pub(super) const fn is_flat(ppem: u32, bold: bool, unit: u16) -> bool {
    matches!((ppem, bold), (12, false) | (16, true)) && matches!(unit, 0x09 | 0x0A | 0x0D)
}

/// 大きさ `ppem` (0 はビットマップの書体) と合成の太字 `bold` の書体での、制御文字 `unit` の幅。
///
/// # 契約
/// - 拒む: 測っていない大きさと、[`slot`] の拒む文字は `None`
/// - 後: 測った幅 @test(sake::wizard wiztext_matches_japanese_windows)
///
/// 篩型で絞らない: 大きさと文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, bool, u16) -> Option<i32>)]
pub(super) fn advance(ppem: u32, bold: bool, unit: u16) -> Option<i32> {
    let at = slot(unit)?;
    let (_, _, widths) = CONTROL_ADVANCES.iter().find(|(size, thick, _)| (*size, *thick) == (ppem, bold))?;
    widths.get(usize::from(at)).copied().map(i32::from)
}

#[cfg(kani)]
mod proofs;
