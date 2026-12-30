//! 命令の一つずつの性質。

use super::*;

/// MDRP・IP・SHC が基準の点からの距離と比で点を動かすこと。
#[test]
fn the_points_move_from_their_references() {
    // 横: 点 0 を 10 動かし、SRP0 0、MDRP 3: 元の距離 40 単位 = 1280 を保つ。続く IP 2 は基準の点 1 (点 0) と 2 (点 3) の真ん中。
    let moved = fitted(&[], &[0x01, 0xB1, 0, 10, 0x38, 0xB2, 2, 3, 0, 0x10, 0xC0, 0x39]).unwrap();
    assert_eq!([moved[0].0, moved[2].0, moved[3].0, moved[4].0], [10, 650, 1290, 1280]);
    // 縦: 点 0 を 5 動かし、SRP1 0、SHC 0: 他の点も 5。
    let shifted = fitted(&[], &[0x00, 0xB1, 0, 5, 0x38, 0xB2, 0, 0, 0, 0x11, 0x35]).unwrap();
    assert_eq!(shifted.iter().map(|point| point.1).collect::<Vec<_>>(), [5, 2565, 2565, 2565, 5]);
    assert_eq!(fitted(&[], &[0xB0, 1, 0x35]), None);
    assert_eq!(fitted(&[], &[0xB0, 9, 0x46]), None);
}

/// IUP は、触った点の間の点は比を保ち、外の点は近い方と同じだけ動かすこと。
#[test]
fn the_untouched_points_keep_their_proportion() {
    let knot = |units: i64, now: i64| Knot { units: Pair { wide: units, tall: 0 }, first: Pair { wide: units * 10, tall: 0 }, now: Pair { wide: now, tall: 0 }, touched: Pair::default(), on: true };
    let (low, high) = (knot(10, 90), knot(30, 330));
    let at = |units: i64| between(&knot(units, 0), &low, &high, Axis::X);
    assert_eq!([at(5), at(10), at(20), at(25), at(30), at(40)], [Some(40), Some(90), Some(210), Some(270), Some(330), Some(430)]);
    assert_eq!(between(&knot(20, 0), &high, &low, Axis::X), Some(210));
    // 命令の IUP[x]: 点 0 と 3 を触り、点 2 は真ん中、点 1 と 4 は端と同じだけ動く。
    let filled = fitted(&[], &[0x01, 0xB3, 3, 20, 0, 10, 0x38, 0x38, 0x31]).unwrap();
    assert_eq!(filled.iter().map(|point| point.0).collect::<Vec<_>>(), [10, 10, 655, 1300, 1300]);
}

/// 軸の向きへの射影はその成分で、斜めの向きは内積を 2.14 で割った値であること。
#[test]
fn the_projection_on_an_axis_is_the_component() {
    assert_eq!((Vector::X.project(7, 9), Vector::Y.project(7, 9)), (Some(7), Some(9)));
    let slant = Vector { x: UNIT, y: UNIT };
    assert_eq!((slant.project(7, 9), slant.project(-7, -9)), (Some(16), Some(-16)));
    assert_eq!((Vector::X.project_by_parts(7, 9), Vector::Y.project_by_parts(7, 9)), (Some(7), Some(9)));
    // 成分ごとに丸めるので、まとめて丸める射影と 1 違うことがある。
    let half = Vector { x: UNIT / 2, y: UNIT / 2 };
    assert_eq!((half.project(1, 1), half.project_by_parts(1, 1)), (Some(1), Some(2)));
}

/// 商は半分を 0 から遠い方へ丸め、0 では割れないこと。
#[test]
fn the_quotient_rounds_away_from_zero() {
    assert_eq!([muldiv(3, 1, 2), muldiv(-3, 1, 2), muldiv(3, 1, -2), muldiv(5, 1, 4)], [Some(2), Some(-2), Some(-2), Some(1)]);
    assert_eq!((muldiv(1, 1, 0), muldiv(i64::MAX, 2, 1)), (None, None));
}

/// SROUND の引数の周期・位相・しきい値。0x48 は周期 1 画素・位相 0・しきい値が半画素で、RTG と同じ。
#[test]
fn the_super_round_reads_its_parts() {
    assert_eq!(Round::superior(0x48, false), Round::Super { period: 64, phase: 0, threshold: 32, slanted: false });
    assert_eq!(Round::superior(0x00, false), Round::Super { period: 32, phase: 0, threshold: 31, slanted: false });
    assert_eq!(Round::superior(0x70, true), Round::Super { period: 45, phase: 33, threshold: 45, slanted: true });
    for distance in -200..200 {
        assert_eq!(Round::superior(0x48, false).of(distance), Round::Grid.of(distance));
    }
}

/// JMPR・JROT は自分の位置から数え、列の外へは移れないこと。
#[test]
fn the_jumps_count_from_their_own_place() {
    // JMPR +3 は続く SHPIX (点 0 を縦に 5) の 2 バイトを飛ばさず、積む命令の次へ移る。
    let skipped = [0x00, 0xB0, 4, 0x1C, 0xB1, 0, 5, 0xB1, 0, 9, 0x38];
    assert_eq!(fitted_with(Set::Whole, &[], &skipped).unwrap()[0].1, 9);
    // JROT は条件が 0 なら移らない。
    let kept = |condition: u8| fitted_with(Set::Whole, &[], &[0x00, 0xB1, 4, condition, 0x78, 0xB1, 0, 5, 0xB1, 0, 9, 0x38]).map(|points| points[0].1);
    assert_eq!((kept(0), kept(1)), (Some(9), Some(9)));
    assert_eq!(fitted_with(Set::Whole, &[], &[0xB0, 100, 0x1C]), None);
}

/// 描く字の集まりは msgothic の使わない命令を断り、全ての集まりは実行すること。
#[test]
fn the_drawn_set_refuses_other_instructions() {
    // DEPTH。
    assert_eq!((Set::Drawn.of(0x24), Set::Whole.of(0x24)), (None, Some(Op::Stack(Stack::Depth))));
    assert_eq!(fitted(&[], &[0x24]), None);
    assert!(fitted_with(Set::Whole, &[], &[0x24]).is_some());
    assert_eq!((Set::Whole.of(0x89), Set::Whole.of(0x28)), (None, None));
}

proptest! {
    /// 単位の向きにした長さは、ほぼ 1 で、符号は元の成分と同じであること。
    #[test]
    fn the_normalized_vectors_have_unit_length(dx in -1_000_000_i64..1_000_000, dy in -1_000_000_i64..1_000_000) {
        prop_assume!(dx != 0 || dy != 0);
        let unit = Vector::normalized(dx, dy).unwrap();
        let length = unit.x.unsigned_abs().pow(2).saturating_add(unit.y.unsigned_abs().pow(2)).isqrt();
        prop_assert!(length.abs_diff(UNIT.unsigned_abs()) <= 3, "{unit:?}");
        prop_assert!(unit.x.signum().saturating_mul(dx.signum()) >= 0 && unit.y.signum().saturating_mul(dy.signum()) >= 0);
    }

    /// 丸めは大きさを丸めて元の符号を付ける。
    #[test]
    fn the_rounding_keeps_the_sign(distance in prop_oneof![Just(0_i64), -100_000_i64..100_000]) {
        for round in [Round::Off, Round::Grid, Round::Half, Round::Double, Round::Down, Round::Up] {
            let got = round.of(distance).unwrap();
            // 距離 0 は正の側に丸める (中央への丸めは 32)。
            if distance != 0 {
                prop_assert_eq!(round.of(distance.saturating_neg()), Some(got.saturating_neg()));
            }
            prop_assert!(got == 0 || got.signum() == distance.signum() || distance == 0);
            prop_assert!(got.abs_diff(distance) <= 64);
        }
    }

    /// どんな命令の列でも、実行は終わる (断るか、点の数を変えない)。
    #[test]
    fn any_program_ends(code in proptest::collection::vec(any::<u8>(), 0..48)) {
        if let Some(points) = fitted_with(Set::Whole, &[], &code) {
            prop_assert_eq!(points.len(), 5);
        }
    }
}

proptest! {
    /// SROUND の周期は上の 2 ビットだけで決まり、位相は周期より小さい。
    #[test]
    fn the_super_round_takes_its_period_from_the_top_bits(code in 0..256_i64, slanted: bool) {
        let parts = |code| match Round::superior(code, slanted) {
            Round::Super { period, phase, threshold: _, slanted } => Some((period, phase, slanted)),
            Round::Off | Round::Grid | Round::Half | Round::Double | Round::Down | Round::Up => None,
        };
        let (period, phase, made) = parts(code).unwrap();
        prop_assert_eq!(made, slanted);
        prop_assert!(period > 0 && phase >= 0 && phase < period);
        prop_assert_eq!(parts(code & 0xC0).map(|parts| parts.0), Some(period));
    }

    /// 命令の無い複合のグリフは部品の点のままで、送り幅の両端は USE_MY_METRICS の部品のもの。
    #[test]
    fn a_join_without_instructions_keeps_the_points(points in proptest::collection::vec((-4000..4000_i64, -4000..4000_i64, any::<bool>()), 1..8), ends in [-4000..4000_i64, -4000..4000_i64]) {
        let contours = vec![points.iter().map(|&(x, y, on)| Point { x, y, on }).collect::<Vec<_>>()];
        let mut machine = blank(&[], &[]).unwrap();
        prop_assert_eq!(machine.join(&contours, [0, 64], Some(ends), &[]), Some(contours));
        prop_assert_eq!(machine.ends_of_advance(), Some(ends));
    }
}
