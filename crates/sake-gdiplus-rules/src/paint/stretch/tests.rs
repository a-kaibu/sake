use proptest::prelude::*;
use sake_geom::Size;

use super::*;

/// 画素 1 つずつの描く先と元の大きさ、核を持つ伸び縮み。
fn stretches() -> impl Strategy<Value = Stretch> {
    (1u32..40, 1u32..40, 1i32..40, 1i32..40, prop_oneof![Just(Kernel::Tent), Just(Kernel::Cubic)])
        .prop_map(|(width, height, wide, high, kernel)| Stretch { dest: Boxed { x: 0, y: 0, width: wide, height: high }, source: Size { width, height }, kernel, folded: false, framed: false })
}

proptest! {
    #[test]
    fn the_ends_are_nothing_and_everything(distance in 0i64..0x200_0000, more in 0i64..0x1_0000, kernel in prop_oneof![Just(Kernel::Tent), Just(Kernel::Cubic)]) {
        prop_assert_eq!(table::area(kernel, -0x400_0000), 0);
        prop_assert_eq!(table::area(kernel, 0x400_0000), 65536);
        prop_assert_eq!(table::area(kernel, distance.saturating_add(0x1_0000)), 65536);
        if kernel == Kernel::Tent {
            prop_assert!(table::area(kernel, distance) <= table::area(kernel, distance.saturating_add(more)));
        }
    }

    /// 重みは、どの列でも全体でほぼ 1。掛ける値を丸めるので、右端の画素が 1 にわずかに届かないことがある (Windows も同じ)。
    #[test]
    fn the_weights_sum_to_one(stretch in stretches(), column: prop::sample::Index) {
        let at = u32::try_from(column.index(usize::try_from(stretch.dest.width)?))?;
        let column = stretch.column(at);
        prop_assert!(column.is_some());
        let sum = column.map(|column| (column.taps.iter().map(|tap| i64::from(tap.weight)).sum::<i64>(), column.bits));
        prop_assert!(matches!(sum, Some((65534..=65536, 16) | (16383..=16384, 14))), "{:?}", sum);
    }

    #[test]
    fn rows_are_inside_the_picture(stretch in stretches(), at in 0u32..40) {
        prop_assert!(stretch.rows(at).iter().all(|tap| (0..i64::from(stretch.source.height)).contains(&tap.at)));
    }

    /// どこも同じ色の画素は、その色のまま (縦の重みが全て絵の中にある時)。
    #[test]
    fn one_color_stays_the_same(stretch in stretches(), column: prop::sample::Index, value: u8, alpha: u8) {
        let at = u32::try_from(column.index(usize::try_from(stretch.dest.width)?))?;
        let shade = value.min(alpha);
        let color = u32::from_le_bytes([shade, shade, shade, alpha]);
        let column = stretch.column(at);
        prop_assert_eq!(column.and_then(|column| column.mix(|_| Ok::<u32, ()>(color)).ok()), Some(color));
        prop_assert_eq!(upright(&[(Tap { at: 0, weight: 65536 }, color)]), color);
    }

    #[test]
    fn halving_and_growing_are_drawn(half in 1u32..40, source in 1u32..40, more in 0i32..40) {
        let halved = Stretch { dest: Boxed { x: 0, y: 0, width: half.cast_signed(), height: 1 }, source: Size { width: half.saturating_mul(2), height: 1 }, kernel: Kernel::Cubic, folded: false, framed: false };
        prop_assert!(!halved.unmeasured());
        let grown = Stretch { dest: Boxed { x: 0, y: 0, width: source.cast_signed().saturating_add(more), height: 1 }, source: Size { width: source, height: 1 }, kernel: Kernel::Cubic, folded: false, framed: false };
        prop_assert!(!grown.unmeasured());
    }
}

proptest! {
    #[test]
    fn a_folded_picture_takes_as_many_rows_as_it_reaches(stretch in stretches(), y in 0_u32..80) {
        let folded = Stretch { folded: true, ..stretch };
        prop_assert!(folded.rows(y).len() >= stretch.rows(y).len());
    }
}
