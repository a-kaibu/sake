//! 形式の番号・標本の数・資源の説明の証明。

use super::describe::{Access, mips};
use super::formats::{NoLevels, Samples, quality};
use super::layout::round;
use super::resource::{Usage, level_floor, purpose};
use super::unit::{Unit, family, typeless, unit};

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
    match round(value, step) {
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
