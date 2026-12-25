//! Direct3D 11 の数と番号の計算の検査。呼び出しとメモリの転送は除く。

use super::constants::fits;
use super::create::{Access, mips};
use super::device::{Accepted, accepted, known_level};
use super::encode::{Tie, half, ones, sint, uint, unorm};
use super::features::answer;
use super::formats::{NoLevels, Samples, quality};
use super::map::allowed;
use super::raster::{scissor, viewport};
use super::resource::{Usage, level_floor, purpose};
use super::surface::mapping;
use super::states::{comparison, factor, filter};
use super::unit::{Unit, family, typeless, unit};
use super::view::{Dimension, Role, part};
use super::{copy, query, store};

/// 箱の寸法は、辺の順が正しいときだけあり、角に足すと反対の角になる。
#[kani::proof]
#[kani::unwind(13)]
fn d3d11_boxes() {
    let corners: [u32; 6] = kani::any();
    let [left, top, front, right, bottom, back] = corners;
    match copy::region(corners) {
        Some((at, [width, height, depth])) => {
            assert!(at == [left, top, front] && width != 0 && height != 0 && depth != 0);
            assert_eq!((left.checked_add(width), top.checked_add(height), front.checked_add(depth)), (Some(right), Some(bottom), Some(back)));
        }
        None => assert!(left >= right || top >= bottom || front >= back),
    }
}

/// 使い方ごとの、結び先と CPU の触り方の条件を一つずつ照合する。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_usage_pairs() {
    let (number, bind, cpu): (u32, u32, u32) = kani::any();
    let usage = Access { usage: number, bind, cpu }.usage();
    let (reads, writes, others) = (cpu & 0x2_0000 != 0, cpu & 0x1_0000 != 0, cpu & !0x3_0000 != 0);
    let output = bind & (0x10 | 0x20 | 0x40 | 0x80) != 0;
    assert_eq!(usage == Some(Usage::Default), number == 0);
    assert_eq!(usage == Some(Usage::Immutable), number == 1 && !reads && !writes && !others && bind != 0);
    assert_eq!(usage == Some(Usage::Dynamic), number == 2 && writes && !reads && !others && bind != 0 && !output);
    assert_eq!(usage == Some(Usage::Staging), number == 3 && (reads || writes) && !others && bind == 0);
}

/// 全ての段の数は、一番長い辺が最後の段で 1 になる数。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_mip_counts() {
    let size: [u32; 3] = kani::any();
    let [width, height, depth] = size;
    let longest = width.max(height).max(depth);
    kani::assume(longest != 0);
    let whole = mips(size, 0).unwrap();
    assert!((1..=32).contains(&whole));
    assert_eq!(longest >> (whole - 1), 1);
    let asked: u32 = kani::any();
    kani::assume(asked != 0);
    assert_eq!(mips(size, asked), (asked <= whole).then_some(asked));
}

/// 受ける旗は実機の受けた五つの組だけで、拒む旗は一つだけ立っている。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_creation_flags() {
    let flags: u32 = kani::any();
    match accepted(flags) {
        Some(Accepted::Made) => assert_eq!(flags & !0x1A9, 0),
        Some(Accepted::Refused(code)) => assert!(flags.is_power_of_two() && code & 0x8000_0000 != 0),
        None => assert!(flags & !0x1A9 != 0),
    }
}

/// 段の番号は、上の桁 9 から 11 と、下の桁の実在する組。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_feature_levels() {
    let level: u32 = kani::any();
    let (major, minor) = (level >> 12, (level >> 8) & 0xF);
    let named = match major {
        9 => minor >= 1 && minor <= 3,
        10 | 11 => minor <= 1,
        _ => false,
    };
    assert_eq!(known_level(level), named && level & 0xFF == 0);
}

/// 答えは、大きさが答えの語の数に合うときだけある (OPTIONS2 は一語長くてもよい)。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_feature_sizes() {
    let (feature, size): (u32, u32) = kani::any();
    if let Some((words, longer)) = answer(feature, size) {
        assert!(feature < 21 && !words.is_empty());
        assert_eq!(size, (words.len() as u32 + u32::from(longer)) * 4);
        assert!(!longer || feature == 14);
    }
}

/// 任意の数で: 形があれば 1 から 32 の数に答え、段は受ける数で 1、他で 0。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_sample_counts() {
    let (samples, count): (Samples, u32) = kani::any();
    let answer = quality(samples, count);
    assert_eq!(answer == Err(NoLevels::Format), samples == Samples::Unknown);
    if samples != Samples::Unknown {
        assert_eq!(answer.is_ok(), count >= 1 && count <= 32);
        let taken = count == 1 || (samples == Samples::All && count.is_power_of_two() && count <= 16);
        assert_eq!(answer == Ok(1), taken);
        assert!(answer.is_err() || taken || answer == Ok(0));
    }
}

/// 覆う単位の画素は、要る画素を含み、余りは単位一つより少ない。
#[kani::proof]
#[kani::unwind(3)]
fn d3d11_units_cover() {
    let (unit, texels): (Unit, u32) = kani::any();
    let [wide, high] = unit.block.edges();
    for (count, edge) in [(unit.across(texels), wide), (unit.down(texels), high)] {
        let covered = u64::from(count) * u64::from(edge);
        assert!(edge != 0 && covered >= u64::from(texels) && covered - u64::from(texels) < u64::from(edge));
    }
}

/// 仲間の形は単位が同じで、仲間の番号は型の無い形か自分自身。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_family_units() {
    let format: u32 = kani::any();
    let head = family(format);
    assert_eq!(family(head), head);
    assert!(head == format || typeless(head));
    // 深さの形 (R32G8X24 と R24G8) も、型の無い仲間と同じ大きさ。
    assert_eq!(unit(format), unit(head));
}

/// 切り上げた値は歩幅の倍数で、元の値から歩幅より離れない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_layout_rounds() {
    let (value, wide): (u32, bool) = kani::any();
    let step = if wide { 16 } else { 4 };
    match store::round(value, step) {
        Some(up) => assert!(up % step == 0 && up >= value && up - value < step),
        None => assert!(value > u32::MAX - step + 1),
    }
}

/// 写し方の番号ごとの、使い方と CPU の触り方の条件を一つずつ照合する。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_map_kinds() {
    let (usage, cpu, kind): (Usage, u32, u32) = kani::any();
    let (reads, writes) = (cpu & 0x2_0000 != 0, cpu & 0x1_0000 != 0);
    let expected = match kind {
        1 => usage == Usage::Staging && reads,
        2 => usage == Usage::Staging && writes,
        3 => usage == Usage::Staging && reads && writes,
        4 | 5 => usage == Usage::Dynamic,
        _ => false,
    };
    assert_eq!(allowed(usage, cpu, kind), expected);
}

/// 番号の次元は次元の番号の逆。
#[kani::proof]
#[kani::unwind(11)]
fn d3d11_view_dimensions() {
    let (role, number, dimension): (Role, u32, Dimension) = kani::any();
    if let Some(found) = role.dimension(number) {
        assert_eq!(role.number(found), Some(number));
    }
    if let Some(number) = role.number(dimension) {
        assert_eq!(role.dimension(number), Some(dimension));
    }
}

/// 範囲は空でなく、全体に収まる。残り全ては終わりが全体の終わり。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_view_ranges() {
    let (all, first, count): (u32, u32, u32) = kani::any();
    let end = u64::from(first) + u64::from(count);
    match part(all, first, count) {
        Some((from, many)) => {
            assert!(from == first && many != 0);
            assert!(if count == u32::MAX { u64::from(from) + u64::from(many) == u64::from(all) } else { many == count && end <= u64::from(all) });
        }
        None => assert!(count == 0 || first >= all || end > u64::from(all)),
    }
}

/// 状態の番号の範囲: D3D11_BLEND・D3D11_COMPARISON_FUNC・D3D11_FILTER の名前のある番号だけ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_state_enums() {
    let value: u32 = kani::any();
    let color = matches!(value, 3 | 4 | 9 | 10 | 16 | 17);
    assert_eq!(factor(value, false), value >= 1 && value <= 19 && value != 12 && value != 13);
    assert_eq!(factor(value, true), factor(value, false) && !color);
    assert_eq!(comparison(value), value.wrapping_sub(1) < 8);
    // 下から拡大縮小の段・拡大・縮小の三つの線の旗 (1・4・0x10)、非等方は 0x55、二つの桁が比べ方と減らし方。
    let (sampling, reduction) = (value & 0x7F, value >> 7);
    assert_eq!(filter(value), reduction < 4 && (sampling & !0x15 == 0 || sampling == 0x55));
}

/// 問い合わせの大きさは、あれば GetData の 4 の倍数の大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_query_sizes() {
    let kind: u32 = kani::any();
    match query::size(kind) {
        Some(size) => assert!(kind < 16 && size % 4 == 0 && size >= 4 && size <= 88),
        None => assert!(kind >= 16),
    }
}

/// 単精度で `most` 倍して偶数へ丸めた値と、全ての 0 以上 1 未満の値で同じ。
fn nearest(most: u32, scale: f32) {
    /// 2^23。0 以上で 2^23 より小さい値に足して引くと、偶数への丸めになる。
    const ONES: f32 = 8_388_608.0;
    let bits: u32 = kani::any();
    let value = f32::from_bits(bits);
    let found = unorm(bits, most, Tie::Even);
    if value >= 0.0 && value < 1.0 && bits < 0x8000_0000 {
        let expected = (value * scale + ONES).to_bits() & 0x7F_FFFF;
        assert_eq!(found, expected);
    } else {
        assert_eq!(found, if value >= 1.0 { most } else { 0 });
    }
}

/// 8 ビットの色。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_unorm_is_nearest() {
    nearest(255, 255.0);
}

/// 整数の形の色 `found` は、`bits` の負でない値の小数を捨てた値を `most` (`top`) で止めたもの。
fn whole(bits: u32, found: u32, (most, top): (u16, f32)) {
    let value = f32::from_bits(bits);
    let kept = f32::from(found as u16);
    if bits >= 0x8000_0000 || value.is_nan() {
        assert_eq!(found, 0);
    } else if value >= top {
        assert_eq!(found, u32::from(most));
    } else {
        assert!(found < u32::from(most) && kept <= value && value < kept + 1.0);
    }
}

/// 8 ビットの整数の形の色。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_uint8_truncates() {
    let bits: u32 = kani::any();
    whole(bits, uint(bits, 8), (255, 255.0));
}

/// 16 ビットの整数の形の色。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_uint_truncates() {
    let bits: u32 = kani::any();
    whole(bits, uint(bits, 16), (65535, 65535.0));
}

/// 生の値の塗りつぶしは、欄の幅の下の桁だけを残す。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_raw_keeps_low_bits() {
    let (value, width): (u32, u32) = (kani::any(), kani::any());
    let kept = value & ones(width);
    if width >= 32 {
        assert_eq!(kept, value);
    } else {
        assert!(kept >> width == 0 && (value ^ kept) << (31 - width) << 1 == 0);
        assert_eq!((value ^ kept) >> width, value >> width);
    }
}

/// 符号つきの整数の形の色は、小数を捨てた値を端で止める。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_sint_truncates() {
    let bits: u32 = kani::any();
    let value = f32::from_bits(bits);
    let found = f32::from(sint(bits, 16) as u16 as i16);
    if value.is_nan() {
        assert!(found == 0.0);
    } else if value.abs() < 32767.0 {
        assert!(found.abs() <= value.abs() && value.abs() < found.abs() + 1.0 && found * value >= 0.0);
    } else {
        assert!(found == if value > 0.0 { 32767.0 } else if value > -32768.0 { -32767.0 } else { -32768.0 });
    }
}

/// 半精度の値は、元の値の側の 0 に近い隣。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_half_truncates() {
    let bits: u32 = kani::any();
    let size = bits & 0x7FFF_FFFF;
    let found = half(bits);
    let (sign, kept) = (found & 0x8000, found & 0x7FFF);
    assert_eq!(sign << 16, bits & 0x8000_0000);
    if size > 0x7F80_0000 {
        assert_eq!(kept, 0x7E00 | ((size >> 13) & 0x3FF));
    } else if size == 0x7F80_0000 {
        assert_eq!(kept, 0x7C00);
    } else {
        // 半精度の有限の値を単精度に戻し、一つ上の値と元の値を挟む。
        let wide = |half: u32| if half >= 0x400 { f32::from_bits((half << 13) + 0x3800_0000) } else { half as f32 / 16_777_216.0 };
        let value = f32::from_bits(size);
        assert!(kept <= 0x7BFF && wide(kept) <= value);
        assert!(kept == 0x7BFF || value < wide(kept + 1));
    }
}

/// 受けた範囲は、寸法が負でなく、深さが 0 から 1 の昇順。
#[kani::proof]
#[kani::unwind(7)]
fn d3d11_viewports() {
    let words: [u32; 6] = kani::any();
    let [left, top, width, height, near, far] = words.map(f32::from_bits);
    match viewport(words) {
        Some(true) => assert!(width >= 0.0 && height >= 0.0 && near >= 0.0 && near <= far && far <= 1.0 && left.is_finite() && top.is_finite()),
        Some(false) => assert!(!(width >= 0.0 && height >= 0.0 && near >= 0.0 && near <= far && far <= 1.0 && left.is_finite() && top.is_finite())),
        None => assert!(left.abs() > 32_769.0 || top.abs() > 32_769.0 || width.abs() > 32_769.0 || height.abs() > 32_769.0),
    }
}

/// 受けた矩形の幅と高さは負でない。
#[kani::proof]
#[kani::unwind(5)]
fn d3d11_scissors() {
    let [left, top, right, bottom]: [i32; 4] = kani::any();
    let words = [left, top, right, bottom].map(i32::cast_unsigned);
    let (width, height) = (i64::from(right) - i64::from(left), i64::from(bottom) - i64::from(top));
    assert_eq!(scissor(words), width >= 0 && height >= 0);
}

/// 受けた範囲は 16 個の組に揃い、シェーダの読める数を超えない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_constant_ranges() {
    let [first, count]: [u32; 2] = kani::any();
    let aligned = first & 0xF == 0 && count & 0xF == 0;
    assert_eq!(fits([first, count]), aligned && u64::from(count) * 16 <= 0x1_0000);
}

/// 段の下限は、受ければいつも正の無限大より小さい数で、指数の無い数は残らない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_level_floor() {
    let bits: u32 = kani::any();
    let (exponent, fraction) = (bits >> 23 & 0xFF, bits & 0x7F_FFFF);
    match level_floor(bits) {
        None => assert!(exponent == 0xFF && (fraction != 0 || bits >> 31 == 0)),
        Some(kept) if exponent == 0 => assert_eq!(kept, bits & 0x8000_0000),
        Some(kept) => assert!(kept == bits && (exponent != 0xFF || bits == 0xFF80_0000)),
    }
}

/// 使い道の旗は、下の 2 桁が CPU の触り方、上の三つの旗が結び先だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_usage_flags() {
    let (usage, bind): (Usage, u32) = kani::any();
    let found = purpose(usage, bind);
    assert_eq!(found & 0xF, match usage {
        Usage::Default | Usage::Immutable => 0,
        Usage::Dynamic => 1,
        Usage::Staging => 3,
    });
    assert_eq!(found >> 4, ((bind >> 3) & 1) | ((bind >> 5) & 1) << 1 | ((bind >> 7) & 1) << 6);
}

/// 面の旗は、下の三つの桁と、他の桁があるかだけで写し方が決まる。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_surface_maps() {
    let (usage, flags): (Usage, u32) = kani::any();
    let found = mapping(usage, flags);
    match usage {
        Usage::Default | Usage::Immutable => assert!(found.is_none()),
        Usage::Staging => assert!(found == if flags == 0 || flags & 4 != 0 { None } else { Some(flags & 3) }),
        Usage::Dynamic => assert!(found == match flags & 7 {
            0 if flags != 0 => Some(0),
            2 => Some(2),
            6 => Some(4),
            _ => None,
        }),
    }
}
