//! ペンの位置の性質。

use super::{Placement, Start};
use proptest::prelude::*;
use sake_raster::gdi::map::Side;

/// 端の値が多く混ざる論理の座標。
fn coordinate() -> impl Strategy<Value = i32> {
    prop_oneof![-100i32..100, any::<i32>(), Just(i32::MIN), Just(i32::MAX)]
}

/// 弧の終わりの 28.4 の装置の座標。
fn fixed() -> impl Strategy<Value = i64> {
    -100_000i64..100_000
}

/// 窓の原点を動かした写像。
fn moved(placement: &mut Placement, (x, y): (i32, i32)) -> bool {
    placement.remap(|map| map.set_origin(Side::Window, sake_raster::geom::Point { x, y })).1
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 論理の点へ移した位置は、写像を変えてもその点で、続く線もそこから始まる。
    #[test]
    fn a_reached_point_stays_logical(point in [coordinate(), coordinate()], origin in (coordinate(), coordinate())) {
        let mut placement = Placement::INITIAL;
        placement.reach(point);
        moved(&mut placement, origin);
        prop_assert_eq!(placement.logical(), point);
        prop_assert_eq!(placement.start(), Start::Logical(point));
    }

    /// 弧の終わりの位置は、初めの写像では 16 で割って切り捨てた画素で、続く線は装置の点から始まる。
    #[test]
    fn a_landed_point_is_the_pixel_it_lies_in((x, y) in (fixed(), fixed())) {
        let mut placement = Placement::INITIAL;
        placement.land((x, y));
        let pixel = |at: i64| i32::try_from(at.div_euclid(16)).unwrap_or(0);
        prop_assert_eq!(placement.logical(), [pixel(x), pixel(y)]);
        prop_assert_eq!(placement.start(), Start::Device((x, y)));
    }

    /// 弧の終わりで一度求めた論理の点は、写像を変えても同じで、続く線はその点を新しい写像で写して始まる。
    #[test]
    fn an_asked_point_survives_a_new_mapping((x, y) in (fixed(), fixed()), origin in (1i32..1000, 1i32..1000)) {
        let mut placement = Placement::INITIAL;
        placement.land((x, y));
        let found = placement.ask();
        prop_assert!(moved(&mut placement, origin));
        prop_assert_eq!(placement.logical(), found);
        prop_assert_eq!(placement.start(), Start::Logical(found));
    }

    /// 論理の点を求める前に写像を変えると、続く線は 28.4 の装置の数そのものを論理の点として始まる。
    #[test]
    fn an_unasked_point_becomes_its_device_number((x, y) in (fixed(), fixed()), origin in (1i32..1000, 1i32..1000)) {
        let mut placement = Placement::INITIAL;
        placement.land((x, y));
        prop_assert!(moved(&mut placement, origin));
        let number = |at: i64| i32::try_from(at).unwrap_or(0);
        prop_assert_eq!(placement.start(), Start::Logical([number(x), number(y)]));
    }

    /// 写し方が変わらなければ、位置の読み方も変わらない。
    #[test]
    fn keeping_the_mapping_keeps_the_reading((x, y) in (fixed(), fixed())) {
        let mut placement = Placement::INITIAL;
        placement.land((x, y));
        prop_assert!(!moved(&mut placement, (0, 0)));
        prop_assert_eq!(placement.start(), Start::Device((x, y)));
    }
}

/// 論理の点を求めても、写像を変えるまで、続く線は装置の点から始まる。
#[test]
fn asking_alone_keeps_the_device_start() {
    let mut placement = Placement::INITIAL;
    placement.land((100, -100));
    assert_eq!(placement.ask(), [6, -7]);
    assert_eq!(placement.start(), Start::Device((100, -100)));
}

proptest! {
    #[test]
    fn a_displaced_placement_keeps_logical_points((across, down) in (-1000i32..1000, -1000i32..1000), (x, y) in (fixed(), fixed()), logical in (coordinate(), coordinate())) {
        let by = sake_raster::geom::Point { x: across, y: down };
        let mut placement = Placement::INITIAL;
        placement.reach([logical.0, logical.1]);
        prop_assert_eq!(placement.displaced(by).logical(), [logical.0, logical.1]);
        placement.land((x, y));
        prop_assert_eq!(placement.displaced(by).start(), Start::Device((x.wrapping_add(i64::from(across).wrapping_mul(16)), y.wrapping_add(i64::from(down).wrapping_mul(16)))));
    }
}

proptest! {
    #[test]
    fn a_remap_after_a_closed_figure_is_told_apart(logical in (coordinate(), coordinate()), at in (fixed(), fixed()), across in 1i32..1000) {
        let mut placement = Placement::INITIAL;
        placement.close_at([logical.0, logical.1], at);
        prop_assert!(!placement.closed_then_remapped());
        prop_assert_eq!(placement.start(), Start::Closed { at, logical: [logical.0, logical.1] });
        prop_assert!(moved(&mut placement, (across, 0)));
        prop_assert!(placement.closed_then_remapped());
        prop_assert_eq!(placement.start(), Start::Logical([logical.0, logical.1]));
    }
}
