//! 写す命令の範囲と行の位置の性質。箱を読んだ行は、全体を読んだ中から箱に入る区画だけを拾った並びと同じになる。

use crate::copy::{Count, Strides};
use super::{alike, constants, copies, inside, lines, region, resolves, starts, twins, updates};
use crate::describe::{linear, plane, volume};
use crate::inputs::{Among, turn, wide};
use crate::resource::{Part, Resource};
use crate::unit::Block;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};

/// 段と枚のある小さな資源。圧縮した形と、二画素で一つの形も混ぜる。
fn resource() -> impl Strategy<Value = Resource<()>> {
    // RGBA8、R32G32B32A32、R8、BC1、BC3、R8G8_B8G8。
    let format = || prop_oneof![Just(28u32), Just(2), Just(61), Just(71), Just(77), Just(68)];
    prop_oneof![
        3 => (format(), 1u32..5, 1u32..5, 1u32..3, 1u32..4).prop_map(|(format, wide, high, mips, array)| plane([wide.saturating_mul(4), high.saturating_mul(4), mips, array, format, 1, 0, 0, 8, 0, 0])),
        1 => (1u32..9, 1u32..9, 1u32..6).prop_map(|(wide, high, deep)| volume([wide, high, deep, 1, 28, 0, 8, 0, 0])),
        1 => (1u32..20, 1u32..4).prop_map(|(wide, array)| linear([wide, 1, array, 28, 0, 8, 0, 0])),
    ].prop_map(|made| made.expect("受ける説明"))
}

/// 四画素の区画の境の多い、小さな数。
fn near() -> impl Strategy<Value = u32> {
    prop_oneof![(0u32..4).prop_map(|cell| cell.saturating_mul(4)), 0u32..14]
}

/// 箱の角: 小さな数と、桁の大きさがばらばらの数。
fn corner() -> impl Strategy<Value = u32> {
    prop_oneof![3 => 0u32..4, 1 => wide()]
}

/// 番 `part` の全体の行の、区画ごとの (列・行・面) と位置。
fn cells(resource: &Resource<()>, part: Part) -> Vec<([u32; 3], u32)> {
    let unit = resource.unit;
    let (starts, len) = lines(unit, part, ([0; 3], part.level.size)).expect("段の中");
    let high = unit.down(part.level.size[1]);
    let places = (0..part.level.size[2]).flat_map(|z| (0..high).map(move |y| (z, y)));
    places.zip(starts).flat_map(|((z, y), start)| (0..len.div_ceil(unit.bytes)).map(move |x| ([x, y, z], start.saturating_add(x.saturating_mul(unit.bytes))))).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 揃った箱の行は、全体の区画のうち箱に入るものと、順も位置も同じ。
    #[test]
    fn a_box_reads_its_share_of_the_whole(resource in resource(), sub in any::<u32>(), ends in [[any::<u32>(), any::<u32>()], [any::<u32>(), any::<u32>()], [any::<u32>(), any::<u32>()]]) {
        let part = resource.part(turn(sub, Among(resource.subs()))).expect("ある番");
        let all = cells(&resource, part);
        let whole: Vec<u32> = all.iter().map(|(_, place)| *place).collect();
        prop_assert!(whole.is_sorted_by(|one, two| two.abs_diff(*one) >= resource.unit.bytes && one < two), "重なる区画");
        // 区画の境で始まり、区画の境か段の端で終わる箱。
        let [wide, high] = resource.unit.block.edges();
        let axes = [0usize, 1, 2].map(|axis| {
            let (size, step) = (part.level.size[axis], [wide, high, 1][axis]);
            let count = size.div_ceil(step);
            let (first, last) = (turn(ends[axis][0], Among(count)), turn(ends[axis][1], Among(count)));
            let (first, last) = (first.min(last), first.max(last));
            (first, last, first.saturating_mul(step), last.saturating_add(1).saturating_mul(step).min(size))
        });
        let (from, extent) = (axes.map(|(_, _, from, _)| from), axes.map(|(_, _, from, end)| end.saturating_sub(from)));
        prop_assert!(inside((from, extent), part.level.size, resource.unit.block));
        let (starts, len) = lines(resource.unit, part, (from, extent)).expect("段の中");
        let found: Vec<u32> = starts.iter().flat_map(|start| (0..len.div_ceil(resource.unit.bytes)).map(move |x| start.saturating_add(x.saturating_mul(resource.unit.bytes)))).collect();
        let expected: Vec<u32> = all.iter().filter(|(cell, _)| cell.iter().zip(axes).all(|(at, (first, last, ..))| (first..=last).contains(at))).map(|(_, place)| *place).collect();
        prop_assert_eq!(found, expected);
    }

    /// 行の位置は、広い整数で一つずつ数えた位置と同じ。一つでも 32 ビットを越えれば拒む。
    #[test]
    fn starts_match_wide_arithmetic(first in wide(), row in wide(), slice in wide(), high in 0u32..6, deep in 0u32..5) {
        let place = |z: u32, y: u32| u64::from(first).saturating_add(u64::from(z).saturating_mul(u64::from(slice))).saturating_add(u64::from(y).saturating_mul(u64::from(row)));
        let expected: Option<Vec<u32>> = (0..deep).flat_map(|z| (0..high).map(move |y| u32::try_from(place(z, y)).ok())).collect();
        prop_assert_eq!(starts(first, Strides { row, slice }, Count { high, deep }), expected);
    }

    /// 箱の両端を並べて数えた答えと、段の中かの答えが同じ。
    #[test]
    fn inside_matches_the_listed_edges(from in [near(), near(), near()], extent in [near(), near(), near()], size in [1u32..13, 1u32..13, 1u32..13], block in prop_oneof![Just(Block::Texel), Just(Block::Pair), Just(Block::Square)]) {
        let extent = extent.map(|long| long.max(1));
        let steps = match block {
            Block::Texel => [1, 1, 1],
            Block::Pair => [2, 1, 1],
            Block::Square => [4, 4, 1],
        };
        let axis = |at: usize| {
            // 境は、段に掛かる区画の両端。
            let edges: Vec<u32> = (0..size[at].div_ceil(steps[at])).flat_map(|cell| [cell.saturating_mul(steps[at]), cell.saturating_add(1).saturating_mul(steps[at])]).collect();
            let end = from[at].saturating_add(extent[at]);
            edges.contains(&from[at]) && (edges.contains(&end) || end == size[at])
        };
        prop_assert_eq!(inside((from, extent), size, block), axis(0) && axis(1) && axis(2));
    }

    /// 箱は、三つの辺のどれも正の長さのときだけ範囲になり、範囲の終わりは箱の終わり。
    #[test]
    fn a_region_ends_where_its_box_ends(corners in [corner(), corner(), corner(), corner(), corner(), corner()]) {
        let [left, top, front, right, bottom, back] = corners;
        let long = [(left, right), (top, bottom), (front, back)].map(|(from, end)| i64::from(end).saturating_sub(i64::from(from)));
        match region(corners) {
            Some((from, extent)) => {
                prop_assert!(long.iter().all(|long| *long > 0));
                prop_assert_eq!((from, extent.map(i64::from)), ([left, top, front], long));
            }
            None => prop_assert!(long.iter().any(|long| *long <= 0)),
        }
    }

    /// 旗は、決まった組だけを受ける。
    #[test]
    fn only_listed_flags_are_taken(flags in prop_oneof![3 => 0u32..16, 1 => any::<u32>()], from in 0u32..64, extent in 1u32..64) {
        prop_assert_eq!(copies(flags), [0, 1, 2, 4, 5, 6].contains(&flags));
        prop_assert_eq!(updates(flags), [0, 1, 2].contains(&flags));
        prop_assert_eq!(constants(([from, 0, 0], [extent, 1, 1]), flags), flags != 0 && from.trailing_zeros() >= 4 && extent.trailing_zeros() >= 4);
    }
}

/// 写せる組は次元と仲間で決まり、全体を写せる組は寸法・段・枚・標本の数も同じ組だけ。
#[test]
fn twins_differ_in_nothing_but_the_format() {
    let made = |size: [u32; 2], [mips, array, format, samples]: [u32; 4]| plane([size[0], size[1], mips, array, format, samples, 0, 0, 0x28, 0, 0]).expect("受ける説明");
    let base = made([16, 8], [2, 3, 28, 1]);
    // 27 は R8G8B8A8 の型の無い形、30 は同じ仲間の R8G8B8A8_UINT、41 は別の仲間の R32_FLOAT。
    for format in [27, 28, 30] {
        let other = made([16, 8], [2, 3, format, 1]);
        assert!(alike(&base, &other) && twins(&base, &other), "{format}");
    }
    let other = made([16, 8], [2, 3, 41, 1]);
    assert!(!alike(&base, &other) && !twins(&base, &other));
    for (size, rest) in [([8, 8], [2, 3, 28, 1]), ([16, 4], [2, 3, 28, 1]), ([16, 8], [1, 3, 28, 1]), ([16, 8], [2, 2, 28, 1])] {
        let other = made(size, rest);
        assert!(alike(&base, &other) && !twins(&base, &other), "{size:?} {rest:?}");
    }
    assert!(!twins(&made([16, 8], [1, 1, 28, 1]), &made([16, 8], [1, 1, 28, 4])));
    let line = linear([16, 1, 1, 28, 0, 8, 0, 0]).expect("受ける説明");
    assert!(!alike(&made([16, 1], [1, 1, 28, 1]), &line));
}

/// まとめられるのは、まとめられる形で、両方が同じ仲間で、写し先が DEFAULT の標本一つの面のとき。
#[test]
fn a_resolve_needs_one_family_and_a_plain_target() {
    let made = |format: u32, samples: u32, usage: u32| plane([16, 8, 1, 1, format, samples, 0, usage, if usage == 0 { 0x28 } else { 8 }, if usage == 2 { 0x1_0000 } else { 0 }, 0]).expect("受ける説明");
    let many = made(28, 4, 0);
    assert!(resolves(&made(28, 1, 0), &many, 28) && resolves(&made(27, 1, 0), &many, 28));
    assert!(!resolves(&made(28, 1, 2), &many, 28), "DYNAMIC の写し先");
    assert!(!resolves(&made(28, 4, 0), &many, 28), "標本の多い写し先");
    assert!(!resolves(&made(41, 1, 0), &many, 28), "仲間でない写し先");
    assert!(!resolves(&made(28, 1, 0), &made(41, 4, 0), 28), "仲間でない写し元");
    // 30 (R8G8B8A8_UINT) は、同じ仲間でも平均の無い整数。
    assert!(!resolves(&made(28, 1, 0), &many, 30) && !resolves(&made(28, 1, 0), &many, 41));
}

proptest! {
    #[test]
    fn twins_and_resolves_need_alike_families(to in resource(), from in resource(), format in 0u32..0x86) {
        prop_assert!(alike(&to, &to) && twins(&to, &to));
        prop_assert_eq!(alike(&to, &from), alike(&from, &to));
        prop_assert!(!twins(&to, &from) || alike(&to, &from));
        if resolves(&to, &from, format) {
            prop_assert!(to.samples == 1 && to.usage == crate::resource::Usage::Default);
            prop_assert_eq!(crate::unit::family(to.format), crate::unit::family(from.format));
        }
    }
}
