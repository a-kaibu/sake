use proptest::prelude::*;

use super::{Bits, Graphics, IDENTITY, Mapping, Mode, Modify, Ratio, Scaled, Side};
use crate::gdi::figure::Sixteenths;
use crate::geom::{Point, Size};

const SCREEN: Size<i32> = Size { width: 1024, height: 768 };

/// 並び `[幅の分子, 幅の分母, 高さの分子, 高さの分母]` の比。
fn ratios([across, over, down, under]: [i32; 4]) -> Size<Ratio> {
    Size { width: Ratio { num: across, den: over }, height: Ratio { num: down, den: under } }
}

fn anisotropic(window: [i32; 2], viewport: [i32; 2]) -> Mapping {
    let mut map = Mapping::INITIAL;
    map.set_mode(Mode::Anisotropic, SCREEN);
    assert_eq!(map.set_extent(Side::Window, window.into()), Ok(Size { width: 1, height: 1 }));
    assert_eq!(map.set_extent(Side::Viewport, viewport.into()), Ok(Size { width: 1, height: 1 }));
    map
}

#[test]
fn fixed_modes_measure_the_screen() {
    let mut map = Mapping::INITIAL;
    assert_eq!(map.set_mode(Mode::LoMetric, SCREEN), Mode::Text);
    assert_eq!((map.extent(Side::Window), map.extent(Side::Viewport)), (Size { width: 2709, height: 2032 }, Size { width: 1024, height: -768 }));
    assert_eq!(map.set_mode(Mode::Twips, SCREEN), Mode::LoMetric);
    assert_eq!(map.extent(Side::Window), Size { width: 15360, height: 11520 });
    assert_eq!(map.set_mode(Mode::Anisotropic, SCREEN), Mode::Twips);
    assert_eq!(map.extent(Side::Window), Size { width: 15360, height: 11520 });
    map.set_mode(Mode::Text, SCREEN);
    assert_eq!((map.extent(Side::Window), map.extent(Side::Viewport)), (Size { width: 1, height: 1 }, Size { width: 1, height: 1 }));
}

#[test]
fn extents_change_only_in_the_free_modes() {
    let mut map = Mapping::INITIAL;
    assert_eq!(map.set_extent(Side::Window, Size { width: 5, height: 5 }), Ok(Size { width: 1, height: 1 }));
    assert_eq!(map.extent(Side::Window), Size { width: 1, height: 1 });
    let mut map = anisotropic([8, 4], [1, 1]);
    assert_eq!(map.set_extent(Side::Window, Size { width: 0, height: 5 }), Err(Size { width: 8, height: 4 }));
    assert_eq!(map.extent(Side::Window), Size { width: 8, height: 4 });
    assert_eq!(map.set_extent(Side::Viewport, Size { width: 5, height: 0 }), Ok(Size { width: 1, height: 1 }));
    assert_eq!(map.extent(Side::Viewport), Size { width: 1, height: 1 });
    map.set_mode(Mode::Isotropic, SCREEN);
    assert_eq!(map.set_extent(Side::Window, Size { width: 0, height: 5 }), Err(Size { width: 2709, height: 2032 }));
}

#[test]
fn scaling_truncates_and_refuses_zero() {
    let mut map = anisotropic([8, 4], [31, 13]);
    assert_eq!(map.scale_extent(Side::Viewport, ratios([3, -1, 5, 3])), Scaled::Done(Size { width: 31, height: 13 }));
    assert_eq!(map.extent(Side::Viewport), Size { width: -93, height: 21 });
    for bad in [[0, 1, 1, 1], [1, 0, 1, 1], [1, 200, 1, 1], [1, 1, 1, 0]] {
        assert_eq!(map.scale_extent(Side::Viewport, ratios(bad)), Scaled::Refused);
    }
    assert_eq!(map.extent(Side::Viewport), Size { width: -93, height: 21 });
    map.set_mode(Mode::Text, SCREEN);
    assert_eq!(map.scale_extent(Side::Window, ratios([0, 0, 0, 0])), Scaled::Done(Size { width: 1, height: 1 }));
}

#[test]
fn isotropic_extents_shrink_when_read() {
    let mut map = Mapping::INITIAL;
    map.set_mode(Mode::Isotropic, SCREEN);
    assert_eq!(map.set_extent(Side::Window, Size { width: 100, height: 100 }), Ok(Size { width: 2709, height: 2032 }));
    assert_eq!(map.set_extent(Side::Viewport, Size { width: 300, height: 200 }), Ok(Size { width: 1024, height: -768 }));
    assert_eq!(map.extent(Side::Viewport), Size { width: 200, height: 200 });
    assert!(map.stretches_across());
    assert_eq!(map.set_extent(Side::Viewport, Size { width: 140, height: 140 }), Ok(Size { width: 200, height: 200 }));
    assert!(!map.stretches_across());
}

#[test]
fn points_follow_the_measured_rounding() {
    let map = anisotropic([8, 4], [1, 1]);
    let mapped = [Point { x: 4, y: 2 }, Point { x: -4, y: -2 }, Point { x: 12, y: 6 }, Point { x: -12, y: -6 }].map(|point| map.to_device(point, Bits::Wide));
    assert_eq!(mapped, [Point { x: 1, y: 1 }, Point { x: 0, y: 0 }, Point { x: 2, y: 2 }, Point { x: -1, y: -1 }]);
    assert_eq!(map.to_logical(Point { x: 3, y: 3 }), Some(Point { x: 24, y: 12 }));
    let mut map = Mapping::INITIAL;
    map.set_graphics(Graphics::Advanced);
    assert!(map.set_world([2.0, 0.0, 0.0, 1.0, 3.0, -2.0]));
    assert_eq!(map.to_device(Point { x: -9, y: -7 }, Bits::Narrow), Point { x: -15, y: -9 });
    // 点の分 -7.5 と原点の分 -1.5 を別々に 0 から遠い側へ丸める。
    assert_eq!(map.to_logical(Point { x: -15, y: -9 }), Some(Point { x: -10, y: -7 }));
}

#[test]
fn the_world_needs_the_advanced_mode() {
    let double = [2.0, 0.0, 0.0, 2.0, 0.0, 0.0];
    let mut map = Mapping::INITIAL;
    assert!(!map.set_world(double) && !map.modify_world(double, Modify::Before));
    map.set_graphics(Graphics::Advanced);
    assert!(!map.set_world([1.0, 1.0, 1.0, 1.0, 0.0, 0.0]));
    assert!(map.set_world(double));
    assert!(map.modify_world([1.0, 0.0, 0.0, 1.0, 5.0, 0.0], Modify::After));
    assert_eq!(map.world(), [2.0, 0.0, 0.0, 2.0, 5.0, 0.0]);
    assert!(map.modify_world(double, Modify::Reset));
    assert_eq!(map.world(), IDENTITY);
}

proptest! {
    /// 平行移動だけと答える写像では、どの点もその量だけ動く。
    #[test]
    fn a_shift_is_what_the_points_do(point in [-100_000..100_000, -100_000..100_000], window in [-1000..1000, -1000..1000], viewport in [-1000..1000, -1000..1000], extent in 1..500, isotropic: bool) {
        let mut map = Mapping::INITIAL;
        map.set_mode(if isotropic { Mode::Isotropic } else { Mode::Anisotropic }, SCREEN);
        let square = Size { width: extent, height: extent };
        prop_assert!(map.set_extent(Side::Window, square).is_ok());
        prop_assert!(map.set_extent(Side::Viewport, square).is_ok());
        map.set_origin(Side::Window, window.into());
        map.set_origin(Side::Viewport, viewport.into());
        let Some(Point { x: dx, y: dy }) = map.shift() else {
            return Err(TestCaseError::fail("同じ伸幅は平行移動"));
        };
        let moved = map.to_device(point.into(), Bits::Narrow);
        prop_assert_eq!((i64::from(moved.x), i64::from(moved.y)), (i64::from(point[0]).saturating_add(dx), i64::from(point[1]).saturating_add(dy)));
    }
}

#[test]
fn sixteenths_return_through_the_map() {
    let map = anisotropic([16, 16], [1, 1]);
    assert_eq!(map.fixed_to_logical(Sixteenths(Point { x: 39, y: -57 })), Some(Point { x: 39, y: -57 }));
    let map = anisotropic([7, 7], [10, -10]);
    for (x, y) in [(3, 5), (-12, 40), (0, 0), (1000, -777)] {
        assert_eq!(map.fixed_to_logical(Sixteenths(Point { x: x * 16, y: y * 16 })), map.to_logical(Point { x, y }));
    }
}
