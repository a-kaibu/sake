//! 形式の番号・標本の数・資源の説明・見え方・状態の証明。

use super::clear::Sheet;
use super::object::chain::spec::{Flaw, check, order};
use sake_raster::shown::Order;
use super::copy::region;
use super::describe::{Access, mips};
use super::device::{Accepted, accepted, known_level};
use super::faces::{Face, Iid, Shape};
use super::features::{Question, answer};
use super::formats::{NoLevels, Samples, quality};
use super::layout::{Multiple, round};
use super::lives::{Counts, Lowered, lower};
use super::map::{MapTarget, allowed, mapping};
use super::mips::{Subs, step};
use super::modes::{Listed, Listing, Unmeasured, listing};
use super::pipeline::fits;
use super::private::{Fetch, fetch};
use super::query::size;
use super::raster::{scissor, viewport};
use super::resource::{Subresource, Shape as Dimensions, Usage, level_floor, purpose};
use super::states::{comparison, factor, filter};
use super::unit::{Unit, family, typeless, unit};
use super::view::{Dimension, Role, Wanted, part};
mod device;
use device::*;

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

/// 切り上げた値は歩幅の倍数で、元の値から歩幅より離れない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_layout_rounds() {
    let (value, wide): (u32, bool) = kani::any();
    let step = if wide { 16 } else { 4 };
    match round(value, Multiple(step)) {
        Some(up) => assert!(up % step == 0 && up >= value && up - value < step),
        None => assert!(value > u32::MAX - step + 1),
    }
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

/// 番号の次元は次元の番号の逆。
#[kani::proof]
#[kani::unwind(12)]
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
    match part(all, Wanted { first, count }) {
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

/// 箱の寸法は、辺の順が正しいときだけあり、角に足すと反対の角になる。
#[kani::proof]
#[kani::unwind(13)]
fn d3d11_boxes() {
    let corners: [u32; 6] = kani::any();
    let [left, top, front, right, bottom, back] = corners;
    match region(corners) {
        Some((at, [width, height, depth])) => {
            assert!(at == [left, top, front] && width != 0 && height != 0 && depth != 0);
            assert_eq!((left.checked_add(width), top.checked_add(height), front.checked_add(depth)), (Some(right), Some(bottom), Some(back)));
        }
        None => assert!(left >= right || top >= bottom || front >= back),
    }
}

/// 写し方の番号ごとの、使い方と CPU の触り方の条件を一つずつ照合する。
#[kani::proof]
#[kani::unwind(1)]
fn d3d11_map_kinds() {
    let (shape, usage, cpu, kind): (Dimensions, Usage, u32, u32) = kani::any();
    let (reads, writes) = (cpu & 0x2_0000 != 0, cpu & 0x1_0000 != 0);
    let expected = match kind {
        1 => usage == Usage::Staging && reads,
        2 => usage == Usage::Staging && writes,
        3 => usage == Usage::Staging && reads && writes,
        4 => usage == Usage::Dynamic,
        5 => usage == Usage::Dynamic && matches!(shape, Dimensions::Buffer),
        _ => false,
    };
    assert_eq!(allowed(MapTarget { shape, usage, cpu }, kind), expected);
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

/// 四角で切った面には、四角の中の画素だけが、元の位置のまま入る。
#[kani::proof]
fn d3d11_cut_sheets() {
    // 掛け算を解けるように、面の寸法は 3 ビット。四角はどの値でも。
    let size = || u32::from(kani::any::<u8>() & 7);
    let (sheet, rect) = (Sheet { start: size(), pitch: size(), height: size(), width: size() }, kani::any::<[i32; 4]>());
    let (x, y) = (size(), size());
    kani::assume(x < sheet.width && y < sheet.height);
    let [left, top, right, bottom] = rect.map(i64::from);
    let inside = (left..right).contains(&i64::from(x)) && (top..bottom).contains(&i64::from(y));
    let found = sheet.cut(4, rect);
    let place = sheet.start + y * sheet.pitch + x * 4;
    let hit = found.is_some_and(|cut| {
        let (dx, dy) = (i64::from(x) - left.max(0), i64::from(y) - top.max(0));
        assert!(cut.pitch == sheet.pitch && cut.width <= sheet.width && cut.height <= sheet.height);
        let hit = (0..i64::from(cut.width)).contains(&dx) && (0..i64::from(cut.height)).contains(&dy);
        assert!(!hit || i64::from(cut.start) + dy * i64::from(cut.pitch) + dx * 4 == i64::from(place));
        hit
    });
    assert_eq!(hit, inside);
}

/// 縮める番は、資源の番の中の、枚の最初の段でない番で、枚と段を読み戻せる。
#[kani::proof]
fn d3d11_mip_step() {
    // 掛け算と割り算を解けるように、番号は 4 ビット。
    let [all, levels, slice, level] = kani::any::<[u8; 4]>().map(|number| u32::from(number & 15));
    kani::assume(level < levels && levels <= all);
    match step(Subs { all, levels }, Subresource { level, slice }) {
        Some(to) => {
            assert!(to % all != 0);
            assert_eq!((to / levels, to % levels), (slice, level));
        }
        None => assert!((slice * levels + level) % all == 0),
    }
}

/// 画面へ出せる 8 ビットずつの四つの形だけが並びを持つ。
#[kani::proof]
#[kani::unwind(1)]
fn dxgi_chain_formats() {
    let format: u32 = kani::any();
    match order(format) {
        Ok(Order::Rgba) => assert!(format == 28 || format == 29),
        Ok(Order::Bgra) => assert!(format == 87 || format == 91),
        Err(Flaw::Early(_)) => unreachable!(),
        Err(Flaw::Late(_) | Flaw::Unmeasured(_)) => assert!(!matches!(format, 28 | 29 | 87 | 91)),
    }
}

/// 通る説明は、標本が 1 か 4 の裏の面で、面の数は 1 から 16。順に入れ替える出し方は標本 1 つで面が 2 以上。
#[kani::proof]
#[kani::unwind(1)]
fn dxgi_chain_descriptions() {
    let desc: [u32; 12] = kani::any();
    let [width, height, format, stereo, samples, quality, usage, buffers, scaling, effect, alpha, flags] = desc;
    let expected: u32 = kani::any();
    if check(desc, expected).is_ok() {
        assert!((height != 0 || width == 0) && matches!(samples, 1 | 4) && (1..=16).contains(&buffers) && order(format).is_ok());
        assert!(stereo == 0 && quality == 0 && usage & !0x4B0 == 0 && scaling == 0 && matches!(effect, 0 | 1 | 3 | 4) && alpha == expected && matches!(flags, 0 | 2 | 0x800 | 0x802));
        assert!(!matches!(effect, 3 | 4) || buffers >= 2 && samples == 1);
        assert!(flags & 0x800 == 0 || matches!(effect, 3 | 4));
    }
}
