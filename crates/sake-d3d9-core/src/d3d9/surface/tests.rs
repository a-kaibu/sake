//! 立体の段の直方体の性質。

use proptest::prelude::*;

use std::rc::Rc;

use sake_ordered::BTreeSet;
use sake_raster::drawing::Mixing;
use sake_raster::geom::Rect;

use super::{Cuboid, Shape};
use crate::d3d9::bits::{A1R5G5B5, A4R4G4B4, A8R8G8B8, DXT1, DXT2, DXT3, DXT5, R5G6B5, X1R5G5B5, X4R4G4B4, X8R8G8B8};

/// D3DFMT_A8R8G8B8 の、一辺が `side` で奥行きが `depth` の段。
const fn level(side: u32, depth: u32) -> Shape {
    Shape { format: 21, usage: 0, pool: 0, width: side, height: side, depth }
}

proptest! {
    /// 写した段は、一画素 4 バイト。収まらない大きさは拒む。
    #[test]
    fn a_shown_copy_takes_four_bytes_a_pixel(width in any::<u32>(), height in any::<u32>()) {
        let shape = Shape { width, height, ..level(1, 1) };
        let wide = u128::from(width).wrapping_mul(u128::from(height)).wrapping_mul(4);
        prop_assert_eq!(shape.shown_bytes(), u32::try_from(wide).ok());
    }

    /// 受けた直方体は段の中にあり、下の段へ写した直方体は元の画素の写る画素を全て含んで段の中にある。
    #[test]
    fn boxes_stay_inside_their_level(words in prop::array::uniform6(0u32..18), down in 0u32..5) {
        let top = level(16, 16);
        let Some(part) = Cuboid::of(words, top) else { return Ok(()) };
        prop_assert!(part.area.right <= 16 && part.area.bottom <= 16 && part.back <= 16);
        let side = (16u32 >> down).max(1);
        let below = part.lowered(down, level(side, side));
        prop_assert!(below.area.right <= side && below.area.bottom <= side && below.back <= side && below.front < below.back);
        for x in part.area.left..part.area.right {
            let at = x >> down;
            prop_assert!(at >= below.area.left && at < below.area.right);
        }
        for z in part.front..part.back {
            let at = z >> down;
            prop_assert!(at >= below.front && at < below.back);
        }
    }

    /// 直方体の行は、直方体にかかる塊のバイトをちょうど覆う。
    #[test]
    fn box_rows_cover_exactly_the_blocks_of_the_box(format in prop::sample::select(vec![21u32, 23, DXT1]), words in prop::array::uniform6(0u32..10)) {
        let shape = Shape { format, ..level(8, 8) };
        let Some(part) = Cuboid::of(words, shape) else { return Ok(()) };
        let (rows, line) = shape.box_rows(part).unwrap();
        let (side, bytes) = shape.cell();
        let (pitch, slice) = (shape.row_bytes().unwrap(), shape.slice_bytes().unwrap());
        let touched: Vec<u32> = rows.iter().flat_map(|start| *start..start.saturating_add(line)).collect();
        let wanted: Vec<u32> = (0..shape.total_bytes().unwrap())
            .filter(|at| {
                let (z, in_slice) = (at.checked_div(slice).unwrap(), at.checked_rem(slice).unwrap());
                let (down, across) = (in_slice.checked_div(pitch).unwrap(), in_slice.checked_rem(pitch).unwrap());
                let (x, y) = (across.checked_div(bytes).unwrap().saturating_mul(side), down.saturating_mul(side));
                z >= part.front && z < part.back && across < shape.line_bytes(shape.width).unwrap() && x >= part.area.left && x < part.area.right && y >= part.area.top && y < part.area.bottom
            })
            .collect();
        prop_assert_eq!(touched, wanted);
    }

    /// 塊に揃えた矩形は、元の矩形を含む最も小さい、塊の境か面の端で終わる矩形。揃っている矩形はそのまま。
    #[test]
    fn aligned_parts_are_the_least_whole_blocks(format in format(), (side, part) in part(14)) {
        let shape = Shape { format, ..level(side, 1) };
        let made = shape.aligned(part);
        let (cell, _) = shape.cell();
        let edges = |start: u32, end: u32| {
            let stops = || (0..=side).filter(|at| at.is_multiple_of(cell) || *at == side);
            (stops().filter(|at| at.is_multiple_of(cell) && *at <= start).max(), stops().find(|at| *at >= end))
        };
        prop_assert_eq!((Some(made.left), Some(made.right)), edges(part.left, part.right));
        prop_assert_eq!((Some(made.top), Some(made.bottom)), edges(part.top, part.bottom));
        prop_assert!(shape.whole_blocks(made));
        prop_assert_eq!(shape.whole_blocks(part), made == part);
    }

    /// アルファを持たない形式の画素はどの並びでも透けず、持つ形式には透ける並びがある。
    #[test]
    fn only_formats_with_alpha_turn_transparent(format in format(), bytes in prop::collection::vec(any::<u8>(), 64)) {
        let shape = Shape { format, ..level(4, 1) };
        let total = usize::try_from(shape.total_bytes().unwrap()).unwrap();
        let clear = |raw: &[u8]| shape.expanded(Rc::new(raw[..total].to_vec())).unwrap().as_chunks::<4>().0.iter().any(|pixel| pixel[3] < 0xFF);
        // DXT1 は、二色が同じで番号が 3 の画素だけが透ける。他は全てのビットが 0 の画素。
        let empty = if format == DXT1 { [0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF].repeat(8) } else { vec![0; 64] };
        if shape.converted().is_some() {
            prop_assert_eq!(clear(&empty), shape.has_alpha());
            prop_assert!(shape.has_alpha() || !clear(&bytes));
        } else {
            prop_assert_eq!(shape.has_alpha(), format == A8R8G8B8);
        }
    }

    /// 一部を開くと、その塊の画素だけが、全体を開いたのと同じになる。4 バイトの形式は開かずにそのまま。
    #[test]
    fn a_part_unpacks_like_the_whole(format in format(), (side, part) in part(10), bytes in prop::collection::vec(any::<u8>(), 400)) {
        let shape = Shape { format, ..level(side, 1) };
        let raw = Rc::new(bytes[..usize::try_from(shape.total_bytes().unwrap()).unwrap()].to_vec());
        let whole = shape.expanded(raw.clone()).unwrap();
        let Some(converted) = shape.converted() else {
            prop_assert!(matches!(format, A8R8G8B8 | X8R8G8B8));
            prop_assert_eq!(whole, raw);
            return Ok(());
        };
        prop_assert!(!matches!(format, A8R8G8B8 | X8R8G8B8));
        prop_assert_eq!(whole.len(), usize::try_from(side.pow(2) << 2).unwrap());
        let mut made = vec![0xA5; whole.len()];
        shape.unpack_part(converted, &raw, part, &mut made).unwrap();
        let inside = shape.aligned(part);
        for (at, (pixel, wanted)) in (0u32..).zip(made.as_chunks::<4>().0.iter().zip(whole.as_chunks::<4>().0)) {
            let (x, y) = (at.checked_rem(side).unwrap(), at.checked_div(side).unwrap());
            let held = (inside.left..inside.right).contains(&x) && (inside.top..inside.bottom).contains(&y);
            prop_assert_eq!(*pixel, if held { *wanted } else { [0xA5; 4] }, "{} {}", x, y);
        }
    }
}

/// `limit` より小さい一辺と、その面の中の空でない矩形。
fn part(limit: u32) -> impl Strategy<Value = (u32, Rect<u32>)> {
    (1..limit).prop_flat_map(|side| {
        let edge = move || (0..side).prop_flat_map(move |start| (Just(start), start.saturating_add(1)..=side));
        (Just(side), edge(), edge()).prop_map(|(side, (left, right), (top, bottom))| (side, Rect { left, top, right, bottom }))
    })
}

/// 面の形式。
fn format() -> impl Strategy<Value = u32> {
    prop::sample::select(vec![A8R8G8B8, X8R8G8B8, R5G6B5, X1R5G5B5, A1R5G5B5, A4R4G4B4, X4R4G4B4, DXT1, DXT2, DXT3, DXT5])
}

/// 二バイトの形式は、全ての値を開いた段の数だけの段で混ぜ、アルファの桁のある形式だけが透ける。
#[test]
fn small_formats_mix_at_the_levels_they_hold() {
    let raw: Rc<Vec<u8>> = Rc::new((0..=u16::MAX).flat_map(u16::to_le_bytes).collect());
    for format in [R5G6B5, X1R5G5B5, A1R5G5B5, A4R4G4B4, X4R4G4B4] {
        let shape = Shape { format, ..level(256, 1) };
        let made = shape.expanded(raw.clone()).unwrap();
        let steps = [2usize, 1, 0, 3].map(|lane| made.as_chunks::<4>().0.iter().map(|pixel| pixel[lane]).collect::<BTreeSet<u8>>().len());
        let [red, green, blue, alpha] = steps.map(|steps| u8::try_from(steps.saturating_sub(1)).unwrap());
        assert_eq!(shape.has_alpha(), alpha > 0, "{format}");
        assert_eq!(shape.mixing(), Mixing::Levels([red, green, blue, alpha.max(1)]), "{format}");
    }
}

proptest! {
    /// 塊の行は全部の画素の行を覆い、一つ減らすと足りない。
    #[test]
    fn rows_cover_every_pixel(format in prop::sample::select(vec![A8R8G8B8, R5G6B5, DXT1, DXT5]), height in any::<u32>()) {
        let shape = Shape { format, usage: 0, pool: 0, width: 1, height: 1, depth: 1 };
        let side = u64::from(shape.cell().0);
        let rows = u64::from(shape.rows(height));
        prop_assert!(rows.saturating_mul(side) >= u64::from(height) && rows.saturating_sub(1).saturating_mul(side) < u64::from(height).max(1));
    }
}
