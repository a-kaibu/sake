use proptest::prelude::*;

use super::*;
use crate::matrix::Order;

/// 四分の一ずつの回転と裏返しの変換。移動は整数で、描く先は 64×64 の中。
fn lined(turns: i32, flip: bool) -> Matrix {
    let turned = Matrix::IDENTITY.translated(Real::from_int(32), Real::from_int(32), Order::Prepend).rotated(Real::from_int(turns.saturating_mul(90)), Order::Prepend);
    if flip { turned.scaled(-Real::ONE, Real::ONE, Order::Prepend) } else { turned }
}

proptest! {
    /// 四分の一の回転と裏返しで、整数の位置に等倍で置くと、元の画素はどれも一度ずつ写る。
    #[test]
    fn quarter_turns_copy_every_pixel_once(width in 1u32..6, height in 1u32..6, turns in 0i32..4, flip: bool) {
        let dest = Boxed { x: 0, y: 0, width: width.cast_signed(), height: height.cast_signed() };
        let tilted = Tilted::new(&lined(turns, flip), Setting { dest, source: Size { width, height }, taken: Boxed { x: 0, y: 0, width: width.cast_signed(), height: height.cast_signed() } }).expect("置ける");
        let mut taken = Vec::new();
        for y in 0..64 {
            for tap in tilted.taps(Line { y, width: 64 }, 0..64, Filter::Nearest).into_iter().flatten() {
                let Tap::Copy(at) = tap else { panic!("写す") };
                taken.push((at.row, at.column));
            }
        }
        taken.sort_unstable();
        let all: Vec<(i64, i64)> = (0..i64::from(height)).flat_map(|row| (0..i64::from(width)).map(move |column| (row, column))).collect();
        prop_assert_eq!(taken, all);
    }

    /// 元の範囲を指定した裏返しの最近傍は、範囲の外の行を拾わない。
    #[test]
    fn nearest_taps_stay_in_the_taken_rows(top in 0i32..8, tall in prop_oneof![-9i32..0, 1i32..10], height in 1i32..20) {
        let taken = Boxed { x: 0, y: top, width: -4, height: tall };
        let tilted = Tilted::new(&Matrix::IDENTITY, Setting { dest: Boxed { x: 0, y: 0, width: 8, height }, source: Size { width: 4, height: 16 }, taken }).expect("置ける");
        let far = top.saturating_add(tall);
        let band = i64::from(top.min(far))..i64::from(top.max(far));
        for y in 0..24 {
            for tap in tilted.taps(Line { y, width: 16 }, 0..16, Filter::Nearest).into_iter().flatten() {
                let Tap::Copy(at) = tap else { panic!("写す") };
                prop_assert!(band.contains(&at.row));
            }
        }
    }

    /// 四分の一の回転と裏返しは軸に沿い、30 度の回転は沿わない。
    #[test]
    fn quarter_turns_keep_the_axes(turns in 0i32..4, flip: bool) {
        let dest = Boxed { x: 0, y: 0, width: 8, height: 8 };
        let taken = Boxed { x: 0, y: 0, width: 4, height: 4 };
        let setting = Setting { dest, source: Size { width: 4, height: 4 }, taken };
        prop_assert!(Tilted::new(&lined(turns, flip), setting).expect("置ける").square());
        let slanted = lined(turns, flip).rotated(Real::from_int(30), Order::Prepend);
        prop_assert!(!Tilted::new(&slanted, setting).expect("置ける").square());
    }

    /// 四分の一の回転を等倍で置くと一対一に並び、倍の大きさでは並ばない。
    #[test]
    fn a_quarter_turn_of_the_same_size_is_one_to_one(turns in 0i32..4, flip: bool) {
        let dest = Boxed { x: 0, y: 0, width: 4, height: 4 };
        let taken = Boxed { x: 0, y: 0, width: 4, height: 4 };
        let tilted = Tilted::new(&lined(turns, flip), Setting { dest, source: Size { width: 4, height: 4 }, taken }).expect("置ける");
        prop_assert!(tilted.one_to_one());
        let doubled = Tilted::new(&lined(turns, flip), Setting { dest: Boxed { width: 8, height: 8, ..dest }, source: Size { width: 4, height: 4 }, taken }).expect("置ける");
        prop_assert!(!doubled.one_to_one());
    }

    /// 同じ色の画素を混ぜると、どの重みでもその色になる。
    #[test]
    fn a_flat_picture_stays_flat(color: u32, across: u8, down: u8, down_first: bool) {
        let cross = Cross { across: Blend { first: 0, weight: across }, down: Blend { first: 0, weight: down }, down_first, rows: (i64::MIN, i64::MAX) };
        prop_assert_eq!(cross.mix(|_| Ok::<u32, ()>(color)), Ok(color));
    }
}
