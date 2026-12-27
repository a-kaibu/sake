//! 塗りつぶす面の性質。分けた面を塗った画素を、見える画素を一つずつ並べた答えと比べる。

use crate::resource::Subresource;
use super::{Sheet, planes, shade, surfaces};
use crate::describe::{buffer, linear, plane, volume};
use crate::resource::{Resource, Shape};
use crate::inputs::{Among, turn};
use crate::view::{Role, check};
use proptest::collection::vec;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use sake_raster::shading::paint::Slab;
use sake_ordered::BTreeMap;

/// 面 `slabs` を塗ったときの、画素の先頭ごとの塗った回数。
fn painted(slabs: &[Slab], pixel: u32) -> BTreeMap<u64, u32> {
    let mut found = BTreeMap::new();
    let wide = |number: usize| u64::try_from(number).expect("64 ビットの数");
    for slab in slabs {
        for (y, x) in (0..slab.height).flat_map(|y| (0..slab.width).map(move |x| (y, x))) {
            let place = wide(slab.offset).saturating_add(u64::from(y).saturating_mul(wide(slab.row))).saturating_add(u64::from(x).saturating_mul(u64::from(pixel)));
            let count: &mut u32 = found.entry(place).or_default();
            *count = count.saturating_add(1);
        }
    }
    found
}

/// 面 `sheet` の画素の先頭のうち、`taken` の選ぶもの。
fn pixels(sheet: &Sheet, pixel: u32, taken: impl Fn(u32, u32) -> bool) -> BTreeMap<u64, u32> {
    let places = (0..sheet.height).flat_map(|y| (0..sheet.width).map(move |x| (y, x))).filter(|(y, x)| taken(*y, *x));
    places.map(|(y, x)| (u64::from(sheet.start).saturating_add(u64::from(y).saturating_mul(u64::from(sheet.pitch))).saturating_add(u64::from(x).saturating_mul(u64::from(pixel))), 1)).collect()
}

/// 面の近くと、整数の端の辺。
fn edge() -> impl Strategy<Value = i32> {
    prop_oneof![10 => -4i32..14, 1 => Just(i32::MIN), 1 => Just(i32::MAX)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 四角で切った面を塗ると、四角の中にある面の画素だけが塗られる。
    #[test]
    fn a_cut_sheet_paints_the_shared_pixels(start in 0u32..100, [width, height] in [1u32..12, 1u32..12], pixel in prop_oneof![Just(1u32), Just(4), Just(16)], more in 0u32..20, rect in [edge(), edge(), edge(), edge()]) {
        let sheet = Sheet { start, pitch: width.saturating_mul(pixel).saturating_add(more), height, width };
        let [left, top, right, bottom] = rect.map(i64::from);
        let expected = pixels(&sheet, pixel, |y, x| (left..right).contains(&i64::from(x)) && (top..bottom).contains(&i64::from(y)));
        let cut = sheet.cut(pixel, rect);
        prop_assert_eq!(cut.is_some(), !expected.is_empty());
        let (slabs, _) = surfaces(&Vec::from_iter(cut), pixel).expect("16 ビットの面");
        prop_assert_eq!(painted(&slabs, pixel), expected);
    }

    /// 幅が 16 ビットを越える面も、全ての画素が一度ずつ塗られる。
    #[test]
    fn a_wide_sheet_is_painted_once(start in 0u32..9, width in prop_oneof![Just(0xFFFFu32), Just(0x1_0000), 0x1_0000u32..0x2_1000], pixel in prop_oneof![Just(1u32), Just(4)]) {
        let sheet = Sheet { start, pitch: width.saturating_mul(pixel), height: 1, width };
        let (slabs, bytes) = surfaces(&[sheet], pixel).expect("16 ビットの面");
        // 端から順に続き、終わりは面の終わり。
        let mut end = usize::try_from(start).expect("小さな数");
        for slab in &slabs {
            prop_assert!(slab.offset == end && slab.width != 0 && slab.height == 1);
            end = end.saturating_add(usize::from(slab.width).saturating_mul(usize::try_from(pixel).expect("小さな数")));
        }
        prop_assert_eq!(u64::try_from(end).expect("64 ビットの数"), u64::from(start).saturating_add(bytes));
        prop_assert_eq!(bytes, u64::from(width).saturating_mul(u64::from(pixel)));
    }

    /// 塗る行のバイト数は面の和。高さが 16 ビットを越える面は拒む。
    #[test]
    fn painted_bytes_add_up(sizes in vec((1u32..9, 1u32..9), 0..5), tall in 0x1_0000u32..0x2_0000) {
        let sheets: Vec<Sheet> = sizes.iter().map(|(pitch, height)| Sheet { start: 0, pitch: *pitch, height: *height, width: 1 }).collect();
        let sum = sizes.iter().map(|(pitch, height)| u64::from(pitch.saturating_mul(*height))).sum::<u64>();
        prop_assert_eq!(surfaces(&sheets, 1).map(|(_, bytes)| bytes), Some(sum));
        prop_assert_eq!(surfaces(&[Sheet { start: 0, pitch: 1, height: tall, width: 1 }], 1), None);
    }

    /// 見え方の面は、見える番 (3D は奥行き) の画素と同じ所にある。
    #[test]
    fn planes_cover_the_seen_parts(kind in 0usize..3, mips in 1u32..4, count in 1u32..5, level in any::<u32>(), ends in [any::<u32>(), any::<u32>()]) {
        let made = [plane([16, 8, mips, count, 28, 1, 0, 0, 0x28, 0, 0]), linear([16, mips, count, 28, 0, 0x28, 0, 0]), volume([16, 8, 4, mips, 28, 0, 0x28, 0, 0])];
        let resource: Resource<()> = made.into_iter().nth(kind).expect("三つの一つ").expect("受ける説明");
        let level = turn(level, Among(mips));
        let part = resource.at(Subresource { level, slice: 0 }).expect("ある段");
        let depth = part.level.size[2];
        let all = if resource.shape == Shape::Volume { depth } else { count };
        let (one, two) = (turn(ends[0], Among(all)), turn(ends[1], Among(all)));
        let (first, last) = (one.min(two), one.max(two));
        // 描く先の次元の番号: 2D の配列は 5、1D の配列は 3、3D は 8。
        let desc = [28, [5u32, 3, 8][kind], level, first, last.abs_diff(first).saturating_add(1), 0];
        let view = check(Role::Target, 0u8, &resource, Some(desc)).expect("受ける見え方");
        let found = planes(&resource, &view).expect("見える番");
        prop_assert_eq!(found.len(), usize::try_from(last.abs_diff(first).saturating_add(1)).expect("小さな数"));
        for (sheet, at) in found.iter().zip(first..) {
            let start = if resource.shape == Shape::Volume {
                part.offset.saturating_add(at.saturating_mul(part.level.slice))
            } else {
                resource.at(Subresource { level, slice: at }).expect("ある番").offset
            };
            prop_assert_eq!(*sheet, Sheet { start, pitch: part.level.row, height: part.level.size[1], width: part.level.size[0] });
        }
    }
}

/// バッファの見え方は、見える要素を一行に並べる。生の見え方は 4 バイトを一画素と数え、構造のバッファは構造の大きさで位置を数える。
#[test]
fn a_buffer_view_is_one_row() {
    let row = |made: Result<Resource<()>, _>, desc: [u32; 6]| {
        let resource = made.expect("受ける説明");
        let view = check(Role::Unordered, 0u8, &resource, Some(desc)).expect("受ける見え方");
        planes(&resource, &view).expect("見える番")
    };
    let sheet = |start: u32, pitch: u32, width: u32| vec![Sheet { start, pitch, height: 1, width }];
    assert_eq!(row(buffer([64, 0, 0xA8, 0, 0, 0]), [28, 1, 2, 3, 0, 0]), sheet(8, 12, 3));
    // 旗 1 は生の見え方 (D3D11_BUFFER_UAV_FLAG_RAW)、形 39 は R32_TYPELESS。
    assert_eq!(row(buffer([64, 0, 0xA8, 0, 0x20, 0]), [39, 1, 4, 8, 1, 0]), sheet(16, 32, 8));
    assert_eq!(row(buffer([160, 0, 0x88, 0, 0x40, 16]), [0, 1, 2, 3, 0, 0]), sheet(32, 48, 12));
}

/// 塗る値は、深さなら深さとステンシル、語の並びなら最初の語、他は色。
#[test]
fn a_view_chooses_its_values() {
    let real = |value: f32| value.to_bits();
    let (depth, mask) = shade(Role::Depth, 45, false, [real(1.0), real(7.0), 0, 0]).expect("深さの形");
    assert_eq!((depth, mask), (vec![0xFF, 0xFF, 0xFF, 7], vec![0xFF; 4]));
    assert_eq!(shade(Role::Unordered, 0, true, [real(9.0), real(1.0), 0, 0]), Some((9u32.to_le_bytes().to_vec(), vec![0xFF; 4])));
    assert_eq!(shade(Role::Target, 28, false, [real(1.0), 0, 0, real(1.0)]), Some((vec![0xFF, 0, 0, 0xFF], vec![0xFF; 4])));
    assert_eq!(shade(Role::Target, 45, false, [0; 4]), None);
}

proptest! {
    #[test]
    fn a_shade_masks_every_byte_it_writes(format in 0u32..0x86, words in any::<bool>(), values in any::<[u32; 4]>(), depth in any::<bool>()) {
        let role = if depth { Role::Depth } else { Role::Target };
        if let Some((pixel, mask)) = shade(role, format, words, values) {
            prop_assert_eq!(pixel.len(), mask.len());
        }
        if words && !depth {
            // 語で塗る面は、どの値でも 4 バイト全てを覆う。
            prop_assert_eq!(shade(role, format, words, values).map(|(_, mask)| mask), Some(vec![0xFF; 4]));
        }
    }
}
