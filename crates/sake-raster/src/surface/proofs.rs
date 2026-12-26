//! 面の画素の計算の証明。

use super::plane::{Format, Rect};

/// 32 ビットの全ての座標の組で、隔たりは 64 ビットの差と同じ (あふれない)。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_distances_cover_every_coordinate() {
    let (from, to): (i32, i32) = kani::any();
    assert_eq!(super::blit::distance(from, to), u32::try_from(i64::from(to) - i64::from(from)).ok());
}

/// 縮尺の番号: 256 までの全ての大きさの組と全ての番号で、七つの写像のどれも転送元の中の画素を指し、番号と共に戻らず、等倍なら同じ番号。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_scaled_pixels_stay_in_the_source() {
    use super::blit::{Along, Scale, scale_index};
    let (from, to, index): (u8, u8, u8) = kani::any();
    let scale = match kani::any::<u8>() { 0 => Scale::Across, 1 => Scale::Down, 2 => Scale::Device, 3 => Scale::DeviceAlpha, 4 => Scale::DeviceOver, 5 => Scale::Middle, _other => Scale::Floor };
    let (from, to, index) = (u32::from(from), u32::from(to), u32::from(index));
    let found = scale_index(scale, Along { from, to }, index);
    // 重なる縦の拡大の最後の画素は、一つ前の画素の要る読み方。
    let alone = scale == Scale::DeviceOver && from == 1 && to > 1;
    assert_eq!(found.is_some(), from > 0 && index < to && !alone);
    if let Some(at) = found {
        assert!(at < from);
        assert!(from != to || at == index);
    }
}

/// 色のキー: 任意の値と全ての形式で、画素のバイトに書いて読み戻しても変わらない値になり、画素のバイトのビットは落とさない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_keys_fit_the_pixel() {
    let (format, low): (Format, u32) = (any_color(), kani::any());
    let key = u64::from(format.keyed(low));
    assert_eq!(key, u64::from(low) % (1 << (8 * format.bytes())));
}

/// 色として読む任意の形式。
#[must_use]
pub fn any_color() -> Format {
    let which: usize = kani::any();
    kani::assume(which < Format::COLORS.len());
    Format::COLORS[which]
}

/// 同じ面の中の違い: 全ての 32 ビットの矩形の組で、共有する画素が無ければ違いは無く、余分な画素は 8 ビットの等倍の `plain` な、
/// 右へ動かす転送にだけある。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_overlaps_differ_only_when_they_share_pixels() {
    use super::blit::{Within, within};
    let (from, to) = (kani::any::<Rect>(), kani::any::<Rect>());
    let format = if kani::any() { Format::Indexed8 } else { Format::Rgb565 };
    let plain: bool = kani::any();
    let Within { extra, floor } = within(format, from, to, plain);
    assert!(extra < 4 && !(floor && extra > 0));
    if floor || extra > 0 {
        assert!(from.left.max(to.left) < from.right.min(to.right) && from.top.max(to.top) < from.bottom.min(to.bottom));
    }
    if extra > 0 {
        assert!(format == Format::Indexed8 && plain && to.left > from.left && to.top <= from.top);
        assert_eq!(i64::from(to.right) - i64::from(to.left), i64::from(from.right) - i64::from(from.left));
    }
}

/// 色の変換に使う形式の、赤・緑・青・α のビットの数と位置。
const fn places(format: Format) -> Option<[(u32, u32); 4]> {
    match format {
        Format::Rgb32 => Some([(8, 16), (8, 8), (8, 0), (0, 0)]),
        Format::Argb32 => Some([(8, 16), (8, 8), (8, 0), (8, 24)]),
        Format::Rgb555 => Some([(5, 10), (5, 5), (5, 0), (0, 0)]),
        Format::Argb1555 => Some([(5, 10), (5, 5), (5, 0), (1, 15)]),
        Format::Rgb565 => Some([(5, 11), (6, 5), (5, 0), (0, 0)]),
        Format::Argb4444 => Some([(4, 8), (4, 4), (4, 0), (4, 12)]),
        Format::Indexed8 => Some([(8, 0), (8, 0), (8, 0), (0, 0)]),
        Format::Rgb24 | Format::Raw(_) => None,
    }
}

/// 色の変換: 全ての形式の組と全ての 32 ビットの画素で、転送先の色の上のビットは転送元の色の上のビットと同じで、
/// 転送先の下のビットは転送元のビットの繰り返し。色に使わないビットは 0。転送元に無い α は全て立つ (X1R5G5B5 から A1R5G5B5 だけは 0)。
#[kani::proof]
#[kani::unwind(9)]
fn ddraw_tints_keep_each_channel() {
    use super::tint::Tint;
    let (from, onto, raw): (Format, Format, u32) = (any_color(), any_color(), kani::any());
    let tint = Tint::new(from, onto);
    assert_eq!(tint.is_some(), from != Format::Rgb24 && onto != Format::Rgb24);
    // 番号の面へは変換しない ([`super::between::way`])。
    kani::assume(onto != Format::Indexed8);
    let (Some(tint), Some(source), Some(target)) = (tint, places(from), places(onto)) else { return };
    let out = tint.apply(raw);
    let mut used = 0u32;
    let which: usize = kani::any();
    kani::assume(which < 4);
    for (bits, shift) in target {
        used |= ((1u32 << bits) - 1) << shift;
    }
    assert_eq!(out & !used, 0);
    let ((bits, shift), (wide, place)) = (source[which], target[which]);
    let digit: u32 = kani::any();
    kani::assume(digit < wide);
    // 上から `digit` 番目のビット。
    let seen = out >> (place + wide - 1 - digit) & 1;
    let expected = if bits == 0 { u32::from(!matches!((from, onto), (Format::Rgb555, Format::Argb1555))) } else { raw >> (shift + bits - 1 - digit % bits) & 1 };
    assert_eq!(seen, expected);
}

/// 表示装置のキー: 色表でない全ての形式の組と全ての 32 ビットのキーと画素で、透けるのは、8 ビットに広げた三つの色がキーと同じ画素か、α が 0 の画素だけ。
#[kani::proof]
#[kani::unwind(9)]
fn ddraw_device_keys_match_one_color() {
    use super::tint::{Key, Tint};
    let (from, onto): (Format, Format) = (any_color(), any_color());
    let (low, raw): (u32, u32) = kani::any();
    let key = Key::device(from, onto, low);
    assert_eq!(key.is_some(), from != Format::Rgb24);
    kani::assume(from != Format::Indexed8);
    let read = if onto.bytes() == 4 { Format::Rgb32 } else { Format::Rgb565 };
    let (Some(key), Some(source), Some(asked)) = (key, Tint::new(from, Format::Rgb32), Tint::new(read, Format::Rgb32)) else { return };
    let clear = match from {
        Format::Argb32 => raw >> 24 == 0,
        Format::Argb1555 => raw & 0x8000 == 0,
        Format::Argb4444 => raw & 0xf000 == 0,
        Format::Rgb32 | Format::Rgb24 | Format::Rgb555 | Format::Rgb565 | Format::Indexed8 | Format::Raw(_) => false,
    };
    assert_eq!(key.drops(raw), clear || source.apply(raw) == asked.apply(low));
}

