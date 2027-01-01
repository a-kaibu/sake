//! 描く命令の組み立ての性質。画素の範囲・読む範囲・三角形の番号を、一つずつ並べた答えと比べる。

use crate::unit::Uses;
use crate::draw::{Elements, Run};
use crate::layout::Level;
use crate::resource::{Part, Subresource};
use super::{Unfit, unfit, Faces, MOST_VERTICES, Span, bounds, depths, faces, field, listed, merge, pixels, rebased, sampler, surface, test, texels, assembled, Assembly, shape, width};
use crate::inputs::wide;
use crate::describe::{self, plane};
use crate::states::{blend, depth, raster, sampler as sampled};
use crate::unit::{Block as Square, serves, unit};
use proptest::collection::vec;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use sake_raster::fixed3d::Block;
use sake_raster::shading::bias::Bias;
use sake_raster::shading::indices::Width;
use sake_raster::shading::mesh::{Cull, FillMode, Shape, Viewport};
use sake_raster::shading::output::{Compare, Depths, Join, Keep, Mix, Side, Stencil, Weight};
use sake_raster::shading::paint::{Field, Pixels, Slab};
use sake_raster::shading::texture::{Reach, Reduction, Sampler, Octets, Texels, Wide};

/// 面の近くと、整数の端の座標。
fn place() -> impl Strategy<Value = i32> {
    prop_oneof![8 => -6i32..16, 1 => Just(i32::MIN), 1 => Just(i32::MAX)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 描いてよい画素は、描く範囲・切り抜き・面の三つに入る画素とちょうど同じ。
    #[test]
    fn bounds_hold_the_shared_pixels(corner in [-6i16..12, -6i16..12], size in [0i16..14, 0i16..14], scissor in proptest::option::of([place(), place(), place(), place()]), edges in [1u16..12, 1u16..12]) {
        let view = Viewport { corner: corner.map(f32::from), size: size.map(f32::from), depths: [0.0, 1.0] };
        let slab = Slab { offset: 0, row: 64, width: edges[0], height: edges[1] };
        let found = bounds(&view, scissor.map(|scissor| scissor.map(i32::cast_unsigned)), &slab);
        let [left, top, right, bottom] = scissor.unwrap_or([0, 0, i32::MAX, i32::MAX]);
        for (axis, (first, end)) in [(left, right), (top, bottom)].into_iter().enumerate() {
            prop_assert!(found[axis].start <= found[axis].end, "逆さの範囲 {:?}", found[axis]);
            let (start, long) = (i32::from(corner[axis]), i32::from(size[axis]));
            for at in 0..16u16 {
                let here = i32::from(at);
                let inside = at < edges[axis] && here >= start && here < start.saturating_add(long) && here >= first && here < end;
                prop_assert_eq!(found[axis].contains(&at), inside, "軸 {} の {}", axis, at);
            }
        }
    }

    /// 読む所は、広い整数で数えた範囲のうちバッファの中にある分。
    #[test]
    fn a_span_matches_wide_arithmetic(base in wide(), size in wide(), first in wide(), count in wide(), whole in wide()) {
        let from = u128::from(first).saturating_mul(u128::from(size)).saturating_add(u128::from(base));
        let end = u128::from(count).saturating_mul(u128::from(size)).saturating_add(from).min(u128::from(whole));
        let found = Span::of(Elements { base, size }, Run { first, count }).within(whole).map(|span| (u128::from(span.offset), u128::from(span.offset).saturating_add(u128::from(span.len))));
        prop_assert_eq!(found, (from < end).then_some((from, end)));
    }

    /// 帯の三角形は続く三つの頂点から成り、並びの三角形は三つずつの頂点から成る。
    #[test]
    fn assembled_shapes_have_whole_corners(corners in vec(any::<u32>(), 0..20)) {
        let triangles = |topology, indexed| assembled(topology, indexed, corners.clone()).map(|(found, kind)| {
            assert_eq!(kind, Assembly::Triangles);
            found
        });
        let lists = triangles(4, true).expect("三角形の並び");
        prop_assert_eq!(&lists[..], &corners[..corners.len().saturating_sub(corners.len() % 3)]);
        prop_assert_eq!(triangles(4, false), Some(lists));
        prop_assert_eq!(assembled(1, true, corners.clone()), Some((corners.clone(), Assembly::Points)));
        let pairs = corners[..corners.len().saturating_sub(corners.len() % 2)].to_vec();
        prop_assert_eq!(assembled(2, true, corners.clone()), Some((pairs, Assembly::Lines)));
        let joined: Vec<u32> = corners.windows(2).flatten().copied().collect();
        prop_assert_eq!(assembled(3, false, corners.clone()), Some((joined, Assembly::Lines)));
        prop_assert_eq!(assembled(3, true, corners.clone()), None);
        let strip = triangles(5, false).expect("帯");
        prop_assert_eq!(strip.len(), corners.len().saturating_sub(2).saturating_mul(3));
        for (found, given) in strip.chunks(3).zip(corners.windows(3)) {
            let (mut found, mut given) = (found.to_vec(), given.to_vec());
            prop_assert_eq!(found[0], given[0]);
            found.sort_unstable();
            given.sort_unstable();
            prop_assert_eq!(found, given);
        }
    }

    /// 数え直した番号に最初の番号を足すと元に戻り、離れすぎた番号だけを拒む。
    #[test]
    fn rebased_numbers_add_back(start in wide(), steps in vec(prop_oneof![8 => 0u32..50, 1 => MOST_VERTICES.saturating_sub(2)..MOST_VERTICES.saturating_add(2)], 0..12)) {
        let given: Vec<u32> = steps.iter().map(|step| start.saturating_add(*step)).collect();
        let least = given.iter().min().copied().unwrap_or(0);
        let near = given.iter().all(|index| index.abs_diff(least) < MOST_VERTICES);
        let found = rebased(given.clone());
        prop_assert_eq!(found.is_some(), near);
        if let Some((small, first)) = found {
            prop_assert_eq!(first, least);
            prop_assert_eq!(small.into_iter().map(|index| index.saturating_add(first)).collect::<Vec<_>>(), given);
        }
    }

    /// 番号のバッファの足りない分は 0 で、全ての番号に同じ値を足す。
    #[test]
    fn missing_indices_are_zero(numbers in vec(any::<u16>(), 0..10), long in any::<bool>(), missing in 0usize..4, more in any::<u32>()) {
        let (width, bytes): (Width, Vec<u8>) = if long {
            (Width::Long, numbers.iter().flat_map(|number| u32::from(*number).to_le_bytes()).collect())
        } else {
            (Width::Short, numbers.iter().flat_map(|number| number.to_le_bytes()).collect())
        };
        let whole = numbers.iter().map(|number| u32::from(*number)).chain(core::iter::repeat_n(0, missing));
        let expected: Vec<u32> = whole.map(|number| number.wrapping_add(more)).collect();
        prop_assert_eq!(listed(width, &bytes, expected.len(), more), expected);
    }
}

/// 上下に折れて進む帯の三角形は、全て同じ向きになる。
#[test]
fn a_strip_keeps_its_winding() {
    let (corners, _) = assembled(5, false, (0..12).collect()).expect("帯");
    let point = |index: u32| (i64::from(index), i64::from(index & 1));
    for corner in corners.chunks(3) {
        let [a, b, c] = [corner[0], corner[1], corner[2]].map(point);
        let cross = |(x, y): (i64, i64), (z, w): (i64, i64)| x.saturating_mul(w).saturating_sub(y.saturating_mul(z));
        let less = |(x, y): (i64, i64), (z, w): (i64, i64)| (x.saturating_sub(z), y.saturating_sub(w));
        assert_eq!(cross(less(b, a), less(c, a)).signum(), -1, "{corner:?}");
    }
    assert_eq!(assembled(5, true, vec![0, 1, 2]), None);
    assert_eq!([0, 6, 10, 11, 12, 13].map(|topology| assembled(topology, false, vec![0, 1, 2])), [const { None }; 6]);
}

/// 形の番号の写しは、使い道の表の描く先・シェーダの資源・深さの形だけを受ける。
#[test]
fn every_known_format_serves_its_use() {
    for format in 0..200 {
        assert!(pixels(format).is_none() || serves(format, Uses(describe::TARGET)), "{format}");
        assert!(texels(format).is_none() || serves(format, Uses(describe::SHADER)), "{format}");
        assert!(depths(format).is_none() || serves(format, Uses(describe::DEPTH)), "{format}");
        let bytes = unit(format).map(|unit| unit.bytes);
        match field(format) {
            Some(Field::Singles(count)) => assert_eq!(bytes.and_then(|bytes| usize::try_from(bytes).ok()), Some(count.saturating_mul(4)), "{format}"),
            Some(Field::Bytes) => assert_eq!(bytes, Some(4), "{format}"),
            None => {}
        }
        if let Some(width) = width(format) {
            assert_eq!(bytes, Some(width.bytes()), "{format}");
        }
        if let Some(Texels::Packed(_)) = texels(format) {
            assert_eq!(unit(format).map(|unit| unit.block), Some(Square::Square), "{format}");
        }
    }
    assert_eq!([0x1C, 0x57, 0x02, 0x29, 0x0A].map(pixels), [Pixels::Rgba, Pixels::Bgra, Pixels::Singles, Pixels::Single, Pixels::Halves].map(Some));
    let blocks = [(0x47, Block::Cut), (0x4A, Block::Listed), (0x4D, Block::Mixed)].map(|(format, block)| (format, Texels::Packed(block)));
    for (format, expected) in blocks.into_iter().chain([(0x1C, Texels::Octets(Octets::Rgba)), (0x29, Texels::Wide(Wide::Single1)), (0x38, Texels::Wide(Wide::Word1)), (0x41, Texels::Octets(Octets::Alpha)), (0x57, Texels::Octets(Octets::Bgra)), (0x15, Texels::Wide(Wide::DeepSingle)), (0x2E, Texels::Wide(Wide::Deep24))]) {
        assert_eq!(texels(format), Some(expected), "{format:#x}");
    }
    assert_eq!([0x14, 0x37, 0x28, 0x2D, 0x29].map(depths), [Some(Depths::Single), Some(Depths::Short), Some(Depths::Plain), Some(Depths::Packed), None]);
}

/// 面は番の先頭と、段の行の歩幅と大きさ。
#[test]
fn a_surface_is_the_part_of_its_level() {
    let resource = plane([16, 8, 2, 3, 28, 1, 0, 0, 0x28, 0, 0]).expect("受ける説明");
    // 段 0 は 64 x 8 の面が 3 枚、その後に段 1。
    assert_eq!(resource.at(Subresource { level: 0, slice: 2 }).and_then(surface), Some(Slab { offset: 1024, row: 64, width: 16, height: 8 }));
    assert_eq!(resource.at(Subresource { level: 1, slice: 1 }).and_then(surface), Some(Slab { offset: 1536 + 128, row: 32, width: 8, height: 4 }));
    assert_eq!([resource.at(Subresource { level: 2, slice: 0 }).and_then(surface), resource.at(Subresource { level: 0, slice: 3 }).and_then(surface)], [None, None]);
}

/// 混ぜる状態の色とアルファの係数・演算・書く色は、それぞれの語から来る。
#[test]
fn a_blend_state_becomes_a_merge() {
    let words = |target: [u32; 8]| {
        let mut desc = [0; 66];
        desc[2..10].copy_from_slice(&target);
        blend(&desc).expect("受ける説明")
    };
    let mixed = words([1, 5, 6, 1, 2, 1, 5, 0b0101]);
    let factor = [0.5f32, 0.25, 1.0, 0.0];
    let found = merge(Some(&mixed), factor.map(f32::to_bits), 1, Pixels::Rgba).expect("確かめた状態");
    let color = Mix { source: Weight::SourceAlpha(false), target: Weight::SourceAlpha(true), join: Join::Add };
    let alpha = Mix { source: Weight::One, target: Weight::Zero, join: Join::Max };
    assert_eq!((found.mixes, found.factor, found.mask), (Some([color, alpha]), factor, [true, false, true, false]));
    // 浮動小数の描く先へも同じ混ぜ方。
    for pixels in [Pixels::Singles, Pixels::Single, Pixels::Halves] {
        assert_eq!(merge(Some(&mixed), [0; 4], 1, pixels).and_then(|merge| merge.mixes), Some([color, alpha]));
    }
    // 標本の覆いの 0 番が 0 なら、どの状態でも書かない。
    assert_eq!(merge(Some(&mixed), [0; 4], 2, Pixels::Rgba).map(|merge| (merge.mixes, merge.mask)), Some((None, [false; 4])));
    assert_eq!(merge(None, [0; 4], u32::MAX, Pixels::Single).map(|merge| (merge.mixes, merge.mask)), Some((None, [true; 4])));
    // 二つ目の色の係数と論理の演算。
    assert_eq!(merge(Some(&words([1, 16, 1, 1, 2, 1, 1, 15])), [0; 4], 1, Pixels::Rgba), None);
    let mut logical = mixed.clone();
    logical[3] = 1;
    assert_eq!(merge(Some(&logical), [0; 4], 1, Pixels::Rgba), None);
}

/// 深さとステンシルの状態の語と基準の値は、それぞれの欄へ写る。
#[test]
fn a_depth_state_becomes_a_test() {
    let words = depth([1, 0, 4, 1, 0x12_34, 1, 2, 3, 5, 6, 7, 8, 7]).expect("受ける説明");
    let found = test(Some(&words), 0x1FF, Depths::Short).expect("確かめた状態");
    let front = Side { fail: Keep::Stay, behind: Keep::Zero, pass: Keep::Replace, compare: Compare::Greater };
    let back = Side { fail: Keep::Invert, behind: Keep::Next, pass: Keep::Before, compare: Compare::AtLeast };
    assert_eq!(found.depth, Some((Compare::AtMost, false)));
    assert_eq!(found.stencil, Some(Stencil { masks: [0x34, 0x12], reference: 0xFF, sides: [front, back] }));
    assert_eq!(found.depths, Depths::Short);
    let none = test(Some(&depth([0; 13]).expect("受ける説明")), 0, Depths::Single).expect("確かめた状態");
    assert_eq!((none.depth, none.stencil), (None, None));
    let first = test(None, 0, Depths::Single).expect("初めの状態");
    assert_eq!((first.depth, first.stencil), (Some((Compare::Less, true)), None));
}

/// 標本の取り方の状態の語は、それぞれの欄へ写る。
#[test]
fn a_sampler_state_becomes_a_sampler() {
    let real = |value: f32| value.to_bits();
    let state = |kind: u32| sampled([kind, 1, 4, 2, real(0.5), 1, 1, real(0.1), real(0.2), real(0.3), real(0.4), real(1.0), real(3.0)]).expect("受ける説明");
    let expected = |blends| Sampler { reduction: Reduction::Weighted, blends, reach: [Reach::Wrap, Reach::Border, Reach::Mirror], bias: 0.5, range: [1.0, 3.0], border: [0.1, 0.2, 0.3, 0.4], anisotropy: 1 };
    // 縮める (0x10)・広げる (4)・段の間 (1)。
    for (kind, blends) in [(0, [false; 3]), (1, [false, false, true]), (4, [false, true, false]), (5, [false, true, true]), (0x10, [true, false, false]), (0x11, [true, false, true]), (0x14, [true, true, false]), (0x15, [true; 3]), (0x55, [true; 3])] {
        assert_eq!(sampler(Some(&state(kind))), Some(expected(blends)), "{kind:#x}");
    }
    // 比べる (0x80)・小さい値 (0x100)・大きい値 (0x180) を選ぶ取り方。比べ方は 7 語目 (ここでは 1 = 常に偽)。
    let reductions = [0x94, 0x115, 0x195].map(|kind| sampler(Some(&state(kind))).map(|found| found.reduction));
    assert_eq!(reductions, [Some(Reduction::Compare(Compare::Never)), Some(Reduction::Minimum), Some(Reduction::Maximum)]);
    assert_eq!([0x200, 0x22].map(|kind| sampled([kind, 1, 4, 2, 0, 1, 1, 0, 0, 0, 0, 0, 0]).is_err()), [true; 2]);
    // 異方性の取り方は上限を持つ。
    let sharp = sampled([0x55, 1, 4, 2, 0, 4, 1, 0, 0, 0, 0, 0, 0]).expect("受ける説明");
    assert_eq!(sampler(Some(&sharp)).map(|found| found.anisotropy), Some(4));
    let first = sampler(None).expect("初めの状態");
    assert_eq!((first.blends, first.reach, first.range), ([true; 3], [Reach::Clamp; 3], [f32::MIN, f32::MAX]));
}

/// 塗り方の状態の、裏の向きと切り方。
#[test]
fn a_raster_state_becomes_faces() {
    let state = |cull: u32, front: u32| raster([3, cull, front, 0, 0, 0x8000_0000, 0, 1, 1, 0, 0]).expect("受ける説明");
    let of = |cull, front| faces(Some(&state(cull, front)), Depths::Single).expect("確かめた状態").cull;
    // 1 は消さない、2 は表、3 は裏を消す。初めは時計回りが表。
    assert_eq!([of(1, 0), of(1, 1), of(2, 0), of(2, 1), of(3, 0), of(3, 1)], [Cull::None, Cull::None, Cull::Clockwise, Cull::Counter, Cull::Counter, Cull::Clockwise]);
    assert_eq!(faces(Some(&state(1, 1)), Depths::Single), Some(Faces { cull: Cull::None, counter: true, clips: false, scissored: true, bias: Bias::default(), fill: FillMode::Solid }));
    assert_eq!(faces(None, Depths::Single), Some(Faces { cull: Cull::Counter, counter: false, clips: true, scissored: false, bias: Bias::default(), fill: FillMode::Solid }));
    let wire = |at: usize, to: u32| {
        let mut words = state(1, 0);
        words[0] = 2;
        words[at] = to;
        faces(Some(&words), Depths::Single).map(|faces| faces.fill)
    };
    // 線と点は偏りがあると止め、三角形は塗り方のまま。
    let flat = faces(None, Depths::Single).expect("初めの状態");
    let raised = Faces { bias: Bias { units: 1, ..flat.bias }, ..flat };
    assert_eq!([Assembly::Triangles, Assembly::Lines, Assembly::Points].map(|kind| shape(kind, &flat)), [Some(Shape::Triangles(FillMode::Solid)), Some(Shape::Lines), Some(Shape::Points)]);
    assert_eq!([Assembly::Triangles, Assembly::Lines, Assembly::Points].map(|kind| shape(kind, &raised)), [Some(Shape::Triangles(FillMode::Solid)), None, None]);
    // 2 は辺だけ。線だけの塗り方の深さの偏りは、整数も傾きも確かめていない。
    assert_eq!([wire(0, 2), wire(3, 1), wire(5, 1.0f32.to_bits()), wire(9, 1)], [Some(FillMode::Edges), None, None, None]);
    for (at, to) in [(0, 1), (9, 1), (10, 1)] {
        let mut other = state(3, 0);
        other[at] = to;
        assert_eq!(faces(Some(&other), Depths::Single), None, "{at} 番目の語");
    }
}

proptest! {
    #[test]
    fn unselected_samples_write_nothing(words in proptest::option::of(vec(0u32..3, 12..13)), factor in any::<[u32; 4]>(), samples in any::<u32>()) {
        let merged = merge(words.as_deref(), factor, samples, pixels(28).expect("R8G8B8A8"));
        if samples & 1 == 0 {
            prop_assert!(merged.is_some_and(|merged| merged.mixes.is_none() && merged.mask == [false; 4]));
        } else if words.is_none() {
            prop_assert!(merged.is_some_and(|merged| merged.mixes.is_none() && merged.mask == [true; 4]));
        }
    }

    #[test]
    fn a_vertex_field_fills_its_format(format in 0u32..0x86) {
        let bytes = match field(format) {
            Some(Field::Singles(count)) => Some(u32::try_from(count).expect("4 まで").wrapping_mul(4)),
            Some(Field::Bytes) => Some(4),
            None => None,
        };
        if let Some(bytes) = bytes {
            prop_assert_eq!(unit(format).map(|unit| unit.bytes), Some(bytes));
        }
    }

    #[test]
    fn comparisons_need_a_comparison_sampler_and_a_depth_like_texture(compared in any::<bool>(), func in 1u32..9, format in 0u32..0x80, kind in 0usize..4) {
        let reduction = [Reduction::Weighted, Reduction::Compare(Compare::of(func).expect("1 から 8")), Reduction::Minimum, Reduction::Maximum][kind];
        let found = unfit(compared, reduction, texels(format));
        let comparing = matches!(reduction, Reduction::Compare(_));
        let readable = matches!(format, 0x15 | 0x29 | 0x2E | 0x38);
        let expected = if comparing != compared { Some(Unfit::Sampler) } else if compared && !readable { Some(Unfit::Texture) } else { None };
        prop_assert_eq!(found, expected);
    }
}

proptest! {
    /// 奥の面は一つ手前の面から面の歩幅だけ先にあり、最初の面は自身で、段は変わらない。
    #[test]
    fn a_deeper_slice_is_whole_pitches_further(offset in any::<u32>(), slice in any::<u32>(), z in 0u32..64) {
        let part = Part { level: Level { offset: 0, row: 4, slice, size: [1, 1, 1] }, offset };
        prop_assert_eq!(part.deeper(0), Some(part));
        let (near, far) = (part.deeper(z), part.deeper(z.saturating_add(1)));
        prop_assert_eq!(far, near.and_then(|near| near.offset.checked_add(slice)).map(|offset| Part { offset, ..part }));
    }
}
