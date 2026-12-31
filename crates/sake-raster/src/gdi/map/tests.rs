use proptest::prelude::*;

use super::{Bits, Graphics, IDENTITY, Mapping, Mode, Modify, Scaled, Side};
use sake_num::Ratio;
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

/// 整数の行列で写した点 (32 ビットの浮動小数点数で正確に表せる大きさ)。
fn turned([x, y]: [i32; 2], matrix: [i32; 6]) -> [i32; 2] {
    let [a, b, c, d, right, down] = matrix;
    let along = |first: i32, second: i32, by: i32| x.wrapping_mul(first).wrapping_add(y.wrapping_mul(second)).wrapping_add(by);
    [along(a, c, right), along(b, d, down)]
}

/// 小さい整数の行列。
fn matrix() -> impl Strategy<Value = [i32; 6]> {
    prop::array::uniform6(-9..10)
}

fn singles(matrix: [i32; 6]) -> super::Matrix {
    matrix.map(super::single)
}

/// 0 でない、小さい伸幅。
fn lengths() -> impl Strategy<Value = [i32; 2]> {
    prop::array::uniform2(prop_oneof![-60..0, 1..60])
}

proptest! {
    /// 二つの変換を合わせた行列は、一つ目、二つ目の順に点を写す。GM_ADVANCED の変換の状態はその行列のまま。
    #[test]
    fn combined_worlds_move_points_one_after_the_other(first in matrix(), then in matrix(), point in prop::array::uniform2(-99..100)) {
        let both = super::combine(singles(first), singles(then));
        prop_assert_eq!(both, singles([
            turned([first[0], first[1]], [then[0], then[1], then[2], then[3], 0, 0]),
            turned([first[2], first[3]], [then[0], then[1], then[2], then[3], 0, 0]),
            turned([first[4], first[5]], then),
        ].concat().try_into().unwrap()));
        let mut map = Mapping::INITIAL;
        prop_assert!(!map.worldly() && map.upright());
        map.set_graphics(Graphics::Advanced);
        prop_assert!(map.modify_world(singles(first), Modify::After) && map.modify_world(singles(then), Modify::After));
        prop_assert_eq!(map.world(), both);
        prop_assert_eq!(map.to_device(point.into(), Bits::Wide), Point::from(turned(turned(point, first), then)));
        // 横と縦が混ざらなければ、横の動きは縦を変えない。
        let [here, right, below] = [[0, 0], [1, 0], [0, 1]].map(|point| turned(turned(point, first), then));
        prop_assert_eq!(map.upright(), here[1] == right[1] && here[0] == below[0]);
        prop_assert_eq!(map.worldly(), (here, right, below) != ([0, 0], [1, 0], [0, 1]));
    }

    /// 原点を動かすと、前の原点を返し、その側の原点だけが動く。
    #[test]
    fn origins_move_by_the_offset(from in any::<[i32; 2]>(), other in any::<[i32; 2]>(), by in any::<[i32; 2]>(), window: bool) {
        let (side, still) = if window { (Side::Window, Side::Viewport) } else { (Side::Viewport, Side::Window) };
        let mut map = Mapping::INITIAL;
        map.set_origin(side, from.into());
        map.set_origin(still, other.into());
        prop_assert_eq!(map.offset_origin(side, by.into()), Point::from(from));
        prop_assert_eq!(map.origin(side), Point { x: from[0].wrapping_add(by[0]), y: from[1].wrapping_add(by[1]) });
        prop_assert_eq!(map.origin(still), Point::from(other));
    }

    /// 伸幅は、自由な写像の間だけ、分数を掛けて 0 の側へ切り捨てた値になる。0 になるか 32 ビットに収まらなければ何も変えない。
    #[test]
    fn extents_scale_by_exact_fractions(mode in 1..=8u32, extent in prop::array::uniform2(prop_oneof![-60..60, any::<i32>()]), by in prop::array::uniform4(prop_oneof![-9..10, any::<i32>()]), window: bool) {
        let mode = Mode::new(mode).unwrap();
        let side = if window { Side::Window } else { Side::Viewport };
        let mut map = Mapping::INITIAL;
        map.set_mode(mode, SCREEN);
        // Isotropic の表示の伸幅は読むたびに縮むので、分数の性質はその前の値で見る。
        prop_assert!(map.set_extent(side, extent.into()).is_ok() || extent.contains(&0));
        let before = map.extent(side);
        prop_assert_eq!(mode.free(), mode == Mode::Isotropic || mode == Mode::Anisotropic);
        if !mode.free() {
            prop_assert_eq!(map.scale_extent(side, ratios(by)), Scaled::Done(before));
            prop_assert_eq!(map.extent(side), before);
            return Ok(());
        }
        let exact = |value: i32, over: i32, under: i32| i64::from(value).wrapping_mul(i64::from(over)).checked_div(i64::from(under)).and_then(|scaled| i32::try_from(scaled).ok()).filter(|scaled| *scaled != 0);
        let (width, height) = (exact(before.width, by[0], by[1]), exact(before.height, by[2], by[3]));
        let scaled = map.scale_extent(side, ratios(by));
        if let (Some(width), Some(height)) = (width, height) {
            prop_assert_eq!(scaled, Scaled::Done(before));
            if mode == Mode::Anisotropic || side == Side::Window {
                prop_assert_eq!(map.extent(side), Size { width, height });
            }
        } else {
            prop_assert_eq!(scaled, Scaled::Refused);
            prop_assert_eq!(map.extent(side), before);
        }
    }

    /// MM_ISOTROPIC の表示の伸幅は、読むと一方だけが縮み、縦と横の倍率が等しくなる (最も近い画素まで)。二度目は変わらない。
    #[test]
    fn isotropic_extents_settle_once(window in lengths(), viewport in lengths()) {
        let mut map = Mapping::INITIAL;
        map.set_mode(Mode::Isotropic, SCREEN);
        prop_assert!(map.set_extent(Side::Window, window.into()).is_ok() && map.set_extent(Side::Viewport, viewport.into()).is_ok());
        map.settle();
        let settled = map;
        map.settle();
        prop_assert_eq!(map, settled);
        let Size { width, height } = map.extent(Side::Viewport);
        prop_assert!(width == viewport[0] || height == viewport[1]);
        prop_assert!(width.abs() <= viewport[0].abs() && height.abs() <= viewport[1].abs());
        // |幅 / 窓の幅| と |高さ / 窓の高さ| の差は、縮めた側の半画素まで。
        let [across, down] = window.map(i32::abs);
        let gap = width.abs().wrapping_mul(down).abs_diff(height.abs().wrapping_mul(across));
        let slack = across.max(down).unsigned_abs();
        prop_assert!(gap.wrapping_mul(2) <= slack);
    }

    /// 整数倍に広げる写像では、どの点も表示へ写して戻すと元の点になる。1/16 画素の点からも同じ点に戻る。点の分と原点の分は
    /// 別々に丸めるので、原点の分が割り切れなければ一つずれることがある。
    #[test]
    fn enlarged_points_return_exactly(point in prop::array::uniform2(-900..900), scale in lengths(), unit in lengths(), window in prop::array::uniform2(-300..300), near in prop::array::uniform2(-300..300i32), whole: bool, world: bool, crossed: bool) {
        // 半分は、原点の分が割り切れる場合。
        let viewport = if whole { [near[0].wrapping_mul(scale[0]), near[1].wrapping_mul(scale[1])] } else { near };
        let mut map = Mapping::INITIAL;
        if world {
            map.set_graphics(Graphics::Advanced);
            // 縦と横を入れ替える写像では、横の倍率が表示の縦の倍率になる。
            let [across, down] = scale;
            let turned = if crossed { [0, down, across, 0, viewport[0], viewport[1]] } else { [across, 0, 0, down, viewport[0], viewport[1]] };
            prop_assert!(map.set_world(singles(turned)));
        } else {
            map = anisotropic(unit, [unit[0].wrapping_mul(scale[0]), unit[1].wrapping_mul(scale[1])]);
            map.set_origin(Side::Window, window.into());
            map.set_origin(Side::Viewport, viewport.into());
        }
        let device = map.to_device(point.into(), Bits::Wide);
        let whole = viewport.iter().zip(scale).all(|(at, by)| at.checked_rem(by) == Some(0));
        let returns = |found: Option<Point<i32>>| found.is_some_and(|found| found.x.abs_diff(point[0]).max(found.y.abs_diff(point[1])) <= u32::from(!whole));
        prop_assert!(returns(map.to_logical(device)), "{:?}", map.to_logical(device));
        let fixed = Sixteenths(Point { x: device.x.wrapping_mul(16), y: device.y.wrapping_mul(16) });
        prop_assert!(returns(map.fixed_to_logical(fixed)), "{:?}", map.fixed_to_logical(fixed));
    }

    /// 横に大きく伸ばす写像かどうかは、長い横線の長さが 1.5 倍以上になるかどうかと同じ (世界の変換が無いとき)。
    #[test]
    fn a_stretch_lengthens_a_long_line(window in lengths(), viewport in lengths()) {
        let map = anisotropic(window, viewport);
        let [from, to] = [0, 10_000].map(|x| map.to_device(Point { x, y: 0 }, Bits::Wide).x);
        let length = to.abs_diff(from);
        prop_assume!(length.abs_diff(15_000) > 2 || viewport[0].abs().wrapping_mul(2) == window[0].abs().wrapping_mul(3));
        prop_assert_eq!(map.stretches_across(), length >= 14_998);
    }

    /// 世界の変換があれば、横か縦の単位の長さが 1.5 倍以上になるときに大きく伸ばす。
    #[test]
    fn a_world_stretches_by_its_longer_unit(matrix in matrix(), over in 1..9i32) {
        let [a, b, c, d, right, down] = matrix;
        prop_assume!(a.wrapping_mul(d) != b.wrapping_mul(c));
        let small = |value: i32| super::single(value) / super::single(over);
        let mut map = Mapping::INITIAL;
        map.set_graphics(Graphics::Advanced);
        prop_assert!(map.set_world([small(a), small(b), small(c), small(d), super::single(right), super::single(down)]));
        let square = |first: i32, second: i32| first.wrapping_mul(first).wrapping_add(second.wrapping_mul(second)).wrapping_mul(4);
        let limit = over.wrapping_mul(over).wrapping_mul(9);
        let longest = square(a, b).max(square(c, d));
        prop_assume!(longest != limit && map.worldly());
        prop_assert_eq!(map.stretches_across(), longest > limit);
    }
}

proptest! {
    /// 整数倍の拡大と答える写像では、二つの点の差が倍率倍になる。
    #[test]
    fn a_magnification_scales_every_difference(first in [-1000..1000, -1000..1000], second in [-1000..1000, -1000..1000], extent in 1..50, across in -6..7, down in -6..7) {
        let mut map = Mapping::INITIAL;
        map.set_mode(Mode::Anisotropic, SCREEN);
        let window = map.set_extent(Side::Window, Size { width: extent, height: extent }).is_ok();
        prop_assert!(window);
        let viewport = Size { width: extent.saturating_mul(across), height: extent.saturating_mul(down) };
        let put = map.set_extent(Side::Viewport, viewport).is_ok();
        let taken = put && across == down && across > 1;
        prop_assert_eq!(map.magnification().is_some(), taken);
        if let Some(times) = map.magnification() {
            let (a, b) = (map.to_device(first.into(), Bits::Narrow), map.to_device(second.into(), Bits::Narrow));
            let times = i64::from(times.get());
            let apart = |from: i32, to: i32| i64::from(from).wrapping_sub(i64::from(to));
            prop_assert_eq!(apart(a.x, b.x), apart(first[0], second[0]).wrapping_mul(times));
            prop_assert_eq!(apart(a.y, b.y), apart(first[1], second[1]).wrapping_mul(times));
        }
    }
}
