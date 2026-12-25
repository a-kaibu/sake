use proptest::prelude::*;

use super::{Bits, Graphics, IDENTITY, Mapping, Mode, Modify, Scaled, Side};

const SCREEN: (i32, i32) = (1024, 768);

fn anisotropic(window: (i32, i32), viewport: (i32, i32)) -> Mapping {
    let mut map = Mapping::INITIAL;
    map.set_mode(Mode::Anisotropic, SCREEN);
    assert_eq!(map.set_extent(Side::Window, window), Ok((1, 1)));
    assert_eq!(map.set_extent(Side::Viewport, viewport), Ok((1, 1)));
    map
}

#[test]
fn fixed_modes_measure_the_screen() {
    let mut map = Mapping::INITIAL;
    assert_eq!(map.set_mode(Mode::LoMetric, SCREEN), Mode::Text);
    assert_eq!((map.extent(Side::Window), map.extent(Side::Viewport)), ((2709, 2032), (1024, -768)));
    assert_eq!(map.set_mode(Mode::Twips, SCREEN), Mode::LoMetric);
    assert_eq!(map.extent(Side::Window), (15360, 11520));
    assert_eq!(map.set_mode(Mode::Anisotropic, SCREEN), Mode::Twips);
    assert_eq!(map.extent(Side::Window), (15360, 11520));
    map.set_mode(Mode::Text, SCREEN);
    assert_eq!((map.extent(Side::Window), map.extent(Side::Viewport)), ((1, 1), (1, 1)));
}

#[test]
fn extents_change_only_in_the_free_modes() {
    let mut map = Mapping::INITIAL;
    assert_eq!(map.set_extent(Side::Window, (5, 5)), Ok((1, 1)));
    assert_eq!(map.extent(Side::Window), (1, 1));
    let mut map = anisotropic((8, 4), (1, 1));
    assert_eq!(map.set_extent(Side::Window, (0, 5)), Err((8, 4)));
    assert_eq!(map.extent(Side::Window), (8, 4));
    assert_eq!(map.set_extent(Side::Viewport, (5, 0)), Ok((1, 1)));
    assert_eq!(map.extent(Side::Viewport), (1, 1));
    map.set_mode(Mode::Isotropic, SCREEN);
    assert_eq!(map.set_extent(Side::Window, (0, 5)), Err((2709, 2032)));
}

#[test]
fn scaling_truncates_and_refuses_zero() {
    let mut map = anisotropic((8, 4), (31, 13));
    assert_eq!(map.scale_extent(Side::Viewport, [3, -1, 5, 3]), Scaled::Done((31, 13)));
    assert_eq!(map.extent(Side::Viewport), (-93, 21));
    for bad in [[0, 1, 1, 1], [1, 0, 1, 1], [1, 200, 1, 1], [1, 1, 1, 0]] {
        assert_eq!(map.scale_extent(Side::Viewport, bad), Scaled::Refused);
    }
    assert_eq!(map.extent(Side::Viewport), (-93, 21));
    map.set_mode(Mode::Text, SCREEN);
    assert_eq!(map.scale_extent(Side::Window, [0, 0, 0, 0]), Scaled::Done((1, 1)));
}

#[test]
fn isotropic_extents_shrink_when_read() {
    let mut map = Mapping::INITIAL;
    map.set_mode(Mode::Isotropic, SCREEN);
    assert_eq!(map.set_extent(Side::Window, (100, 100)), Ok((2709, 2032)));
    assert_eq!(map.set_extent(Side::Viewport, (300, 200)), Ok((1024, -768)));
    assert_eq!(map.extent(Side::Viewport), (200, 200));
    assert!(map.stretches_across());
    assert_eq!(map.set_extent(Side::Viewport, (140, 140)), Ok((200, 200)));
    assert!(!map.stretches_across());
}

#[test]
fn points_follow_the_measured_rounding() {
    let map = anisotropic((8, 4), (1, 1));
    let mapped = [(4, 2), (-4, -2), (12, 6), (-12, -6)].map(|point| map.to_device(point, Bits::Wide));
    assert_eq!(mapped, [(1, 1), (0, 0), (2, 2), (-1, -1)]);
    assert_eq!(map.to_logical((3, 3)), Some((24, 12)));
    let mut map = Mapping::INITIAL;
    map.set_graphics(Graphics::Advanced);
    assert!(map.set_world([2.0, 0.0, 0.0, 1.0, 3.0, -2.0]));
    assert_eq!(map.to_device((-9, -7), Bits::Narrow), (-15, -9));
    // 点の分 -7.5 と原点の分 -1.5 を別々に 0 から遠い側へ丸める。
    assert_eq!(map.to_logical((-15, -9)), Some((-10, -7)));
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
    fn a_shift_is_what_the_points_do(point in (-100_000..100_000, -100_000..100_000), window in (-1000..1000, -1000..1000), viewport in (-1000..1000, -1000..1000), extent in 1..500, isotropic: bool) {
        let mut map = Mapping::INITIAL;
        map.set_mode(if isotropic { Mode::Isotropic } else { Mode::Anisotropic }, SCREEN);
        prop_assert!(map.set_extent(Side::Window, (extent, extent)).is_ok());
        prop_assert!(map.set_extent(Side::Viewport, (extent, extent)).is_ok());
        map.set_origin(Side::Window, window);
        map.set_origin(Side::Viewport, viewport);
        let Some((dx, dy)) = map.shift() else {
            return Err(TestCaseError::fail("同じ伸幅は平行移動"));
        };
        let moved = map.to_device(point, Bits::Narrow);
        prop_assert_eq!((i64::from(moved.0), i64::from(moved.1)), (i64::from(point.0).saturating_add(dx), i64::from(point.1).saturating_add(dy)));
    }
}

#[test]
fn sixteenths_return_through_the_map() {
    let map = anisotropic((16, 16), (1, 1));
    assert_eq!(map.fixed_to_logical((39, -57)), Some((39, -57)));
    let map = anisotropic((7, 7), (10, -10));
    for (x, y) in [(3, 5), (-12, 40), (0, 0), (1000, -777)] {
        assert_eq!(map.fixed_to_logical((x * 16, y * 16)), map.to_logical((x, y)));
    }
}
