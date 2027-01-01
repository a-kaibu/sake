//! 面の形と Lock の範囲の性質。画素を一つずつ数える素直な形と比べる。

use super::{Area, Copying, Held, LockFlags, Shape, Span, packing, takes_flags};
use proptest::collection::vec;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, proptest};
use proptest::sample::select;
use sake_raster::geom::{Point, Rect};

/// 塊の一辺と大きさの違う形式。
const FORMATS: [u32; 8] = [20, 21, 23, 28, 36, 116, 0x3154_5844, 0x3554_5844];

/// 一辺の小さい形。
fn shapes() -> impl Strategy<Value = Shape> {
    (select(FORMATS.to_vec()), 1..20u32, 1..20u32, 1..5u32).prop_map(|(format, width, height, depth)| Shape { format, usage: 0, pool: 0, samples: 0, width, height, depth })
}

/// 形の内と外の両方の範囲。
fn spans() -> impl Strategy<Value = Span> {
    let at = || -4..24i32;
    (at(), at(), at(), at(), -2..7i32, -2..7i32).prop_map(|(left, top, right, bottom, front, back)| Span { rect: Rect { left, top, right, bottom }, front, back })
}

/// 画素の位置 `at` が `from..to` にあるか。
fn covers(from: i32, to: i32, at: u32) -> bool {
    i64::from(from) <= i64::from(at) && i64::from(at) < i64::from(to)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn rows_hold_every_block_in_words((shape, huge) in (shapes(), any::<(u32, u32, u32)>())) {
        let packing = packing(shape.format);
        prop_assert!(packing.is_some());
        for shape in [shape, Shape { width: huge.0, height: huge.1, depth: huge.2, ..shape }] {
            let side = packing.map_or(1, |packing| u128::from(packing.side));
            let row = u128::from(shape.width).div_ceil(side).saturating_mul(packing.map_or(0, |packing| u128::from(packing.bytes)));
            let pitch = row.next_multiple_of(4);
            let count = u128::from(shape.height).div_ceil(side);
            let rows = u32::try_from(pitch).ok().map(|pitch| (pitch, u32::try_from(count).unwrap_or(u32::MAX)));
            prop_assert_eq!(shape.rows(), rows);
            let all = rows.and(u32::try_from(pitch.saturating_mul(count)).ok()).and_then(|_| u32::try_from(pitch.saturating_mul(count).saturating_mul(u128::from(shape.depth))).ok());
            prop_assert_eq!(shape.bytes(), all);
            prop_assert_eq!(shape.slice_bytes().and_then(|slice| slice.checked_mul(shape.depth)), all);
            prop_assert_eq!(shape.pixels(), u32::try_from(u64::from(shape.width).saturating_mul(u64::from(shape.height))).ok());
            prop_assert_eq!(shape.volume_desc(), all.map(|bytes| [shape.format, 2, shape.usage, shape.pool, bytes, shape.width, shape.height, shape.depth]));
        }
    }

    #[test]
    fn within_keeps_the_pixels_of_both((shape, span) in (shapes(), spans())) {
        let inside = |area: Area, x: u32, y: u32, z: u32| (area.rect.left..area.rect.right).contains(&x) && (area.rect.top..area.rect.bottom).contains(&y) && (area.front..area.back).contains(&z);
        let made = span.within(shape);
        let mut any = false;
        for z in 0..shape.depth {
            for y in 0..shape.height {
                for x in 0..shape.width {
                    let both = covers(span.rect.left, span.rect.right, x) && covers(span.rect.top, span.rect.bottom, y) && covers(span.front, span.back, z);
                    any |= both;
                    prop_assert_eq!(made.is_some_and(|area| inside(area, x, y, z)), both);
                }
            }
        }
        prop_assert_eq!(made.is_some(), any);
    }

    #[test]
    fn a_span_that_fits_is_placed_inside((shape, span, base) in (shapes(), spans(), any::<u32>())) {
        let area = shape.area();
        prop_assert_eq!((area.rect, area.front, area.back), (shape.bounds(), 0, shape.depth));
        if span.fits(shape) {
            let kept = span.within(shape).map(|area| [area.rect.left, area.rect.top, area.rect.right, area.rect.bottom, area.front, area.back].map(u32::cast_signed));
            prop_assert_eq!(kept, Some([span.rect.left, span.rect.top, span.rect.right, span.rect.bottom, span.front, span.back]));
            let placed = span.placed(shape, base);
            prop_assert!(placed.is_some());
            if let (Some(placed), Some(packing), Some(total)) = (placed, packing(shape.format), shape.bytes()) {
                let offset = placed.bits.wrapping_sub(base);
                prop_assert_eq!(placed.slice.checked_mul(shape.depth), Some(total));
                prop_assert!(offset.checked_add(packing.bytes).is_some_and(|end| end <= total));
                let (slice, inner) = (offset.checked_div(placed.slice), offset.checked_rem(placed.slice));
                prop_assert_eq!(slice, u32::try_from(span.front).ok());
                let row = inner.and_then(|inner| inner.checked_div(placed.pitch));
                prop_assert_eq!(row, u32::try_from(span.rect.top).ok().and_then(|top| top.checked_div(packing.side)));
                let column = inner.and_then(|inner| inner.checked_rem(placed.pitch)).and_then(|byte| byte.checked_div(packing.bytes));
                prop_assert_eq!(column, u32::try_from(span.rect.left).ok().and_then(|left| left.checked_div(packing.side)));
            }
        }
    }

    #[test]
    fn only_a_first_level_takes_a_discard((pool, flags, first) in (0..4u32, any::<u32>(), any::<bool>()), usage in select(vec![0u32, 0x200])) {
        let shape = Shape { format: 21, usage, pool, samples: 0, width: 4, height: 4, depth: 1 };
        let plain = flags & !0x8810 == 0;
        let discards = flags & 0x2000 != 0 && flags & 0x10 == 0;
        prop_assert_eq!(takes_flags(Held::Own, shape, LockFlags(flags)), plain);
        prop_assert_eq!(takes_flags(Held::Flat { first }, shape, LockFlags(flags)), pool != 0 || plain || (first && discards));
        prop_assert_eq!(takes_flags(Held::Solid { first }, shape, LockFlags(flags)), plain || (first && discards && usage == 0x200));
        let common = takes_flags(Held::Flat { first }, shape, LockFlags(flags & 0x8810));
        prop_assert!(common);
    }

    #[test]
    fn copied_rows_are_the_bytes_of_the_rectangle(
        (from_pitch, into_pitch, part, at) in (1..12u32, 1..12u32, (0..6u32, 0..5u32, 0..6u32, 0..5u32), (0..6u32, 0..5u32)),
        from in vec(any::<u8>(), 0..80),
        into in (0..80usize).prop_flat_map(|len| (Just(len), vec(any::<u8>(), len))),
    ) {
        let part = Rect { left: part.0, top: part.1, right: part.0.saturating_add(part.2), bottom: part.1.saturating_add(part.3) };
        let at = Point { x: at.0, y: at.1 };
        let mut made = into.1.clone();
        let done = Copying { from: &from, from_pitch, into_pitch, part, at }.onto(&mut made);
        let index = |pitch: u32, x: u32, y: u32| usize::try_from(y.saturating_mul(pitch).saturating_add(x)).ok();
        let (width, height) = (part.right.saturating_sub(part.left), part.bottom.saturating_sub(part.top));
        let mut expected = into.1.clone();
        let mut outside = false;
        for y in 0..height {
            let source = index(from_pitch, part.left, part.top.saturating_add(y));
            let target = index(into_pitch, at.x, at.y.saturating_add(y));
            let row = source.and_then(|source| from.get(source..source.saturating_add(usize::try_from(width).unwrap_or(0))));
            let slot = target.and_then(|target| expected.get_mut(target..target.saturating_add(usize::try_from(width).unwrap_or(0))));
            let (Some(row), Some(slot)) = (row, slot) else {
                outside = true;
                break;
            };
            slot.copy_from_slice(row);
        }
        prop_assert_eq!(done.is_none(), outside);
        prop_assert_eq!(made, expected);
    }
}
