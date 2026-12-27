//! 命令の実行を、FreeType の輪郭と、手で追える短い命令の列と比べる。

use super::{Axis, Code, Compatible, Knot, Machine, Pair, Ppem, Program, Raster, Set, between, subpixel};
use super::op::{Op, Stack};
use super::round::Round;
use super::vector::{UNIT, Vector, muldiv};
use crate::cleartype::{Dropout, Point};
use proptest::prelude::*;
use crate::sysface::FontFile;
use crate::ttf::OutlinePoint;
use sake_testkit::machine_font;

/// msgothic.ttc。
fn gothic() -> FontFile {
    FontFile::parse(&machine_font("msgothic.ttc").unwrap()).unwrap()
}

/// 命令の無いフォントの、em が 64 単位で横 32・縦 64 画素の機械。CVT は 10 と -3。
pub(super) fn blank<'a>(functions: &'a [u8], prepare: &'a [u8]) -> Option<Machine<'a>> {
    Machine::prepared(Program { functions, prepare, controls: &[0, 10, 0xFF, 0xFD], twilight: 4, storage: 4, set: Set::Drawn }, 64, Ppem { wide: 32, tall: 64 }, Raster::Bilevel)
}

/// 四角の輪郭。
fn square() -> Vec<Vec<OutlinePoint>> {
    vec![[(0, 0), (0, 40), (20, 40), (40, 40), (40, 0)].map(|(x, y)| OutlinePoint { x, y, on: true }).to_vec()]
}

/// 四角に命令 `code` を実行した点。
fn fitted(functions: &[u8], code: &[u8]) -> Option<Vec<(i64, i64)>> {
    fitted_with(Set::Drawn, functions, code)
}

/// 命令の集まり `set` で四角に命令 `code` を実行した点。
fn fitted_with(set: Set, functions: &[u8], code: &[u8]) -> Option<Vec<(i64, i64)>> {
    let program = Program { functions, prepare: &[], controls: &[0, 10, 0xFF, 0xFD], twilight: 4, storage: 4, set };
    let mut machine = Machine::prepared(program, 64, Ppem { wide: 32, tall: 64 }, Raster::Bilevel)?;
    Some(machine.fit(&square(), [0, 40], code)?.concat().iter().map(|point| (point.x, point.y)).collect())
}

/// 輪郭の一回りを、続く制御点の真ん中の点を足して 1/128 画素にし、続く同じ点を除いて、最も小さい並びから始めた点の列にする
/// (始める点は読み手ごとに違う)。
fn canonical(contour: &[Point]) -> Vec<(i64, i64, bool)> {
    let mut kept: Vec<(i64, i64, bool)> = Vec::new();
    for (point, next) in contour.iter().zip(contour.iter().cycle().skip(1)) {
        let mut keep = |point| {
            if kept.last() != Some(&point) {
                kept.push(point);
            }
        };
        keep((point.x.saturating_mul(2), point.y.saturating_mul(2), point.on));
        if !point.on && !next.on {
            keep((point.x.saturating_add(next.x), point.y.saturating_add(next.y), true));
        }
    }
    while kept.len() > 1 && kept.first() == kept.last() {
        kept.pop();
    }
    (0..kept.len()).map(|start| [&kept[start..], &kept[..start]].concat()).min().unwrap_or_default()
}

/// MS PGothic の 37 番おきのグリフの 24 画素の輪郭の点の FNV-1a が、freetype-py 2.13 (FT_LOAD_TARGET_MONO) の点を同じ形にしたものと同じこと
/// (一点だけの輪郭は除く)。24 画素は座標の半端が出ないので、丸めの規則の違いは現れない。
#[test]
fn the_hinted_outline_is_that_of_freetype() {
    let file = gothic();
    let size = Ppem { wide: 24, tall: 24 };
    let mut hash = 0x811c_9dc5u32;
    let mut points = 0;
    for glyph in (1..22289).step_by(37) {
        for contour in file.hinted(&file.faces[2], glyph, size).unwrap().contours.iter().filter(|contour| contour.len() > 1) {
            for (x, y, on) in canonical(contour) {
                points += 1;
                for value in [x, y, i64::from(on)] {
                    for byte in i32::try_from(value).unwrap().to_le_bytes() {
                        hash = (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
                    }
                }
            }
        }
    }
    assert_eq!((points, hash), (38012, 0x617e_e724));
    assert_eq!(file.hinted(&file.faces[2], u16::MAX, size), None);
}

/// 三つの面の全てのグリフの命令が、縦と横の違う大きさでも断られずに終わること。
#[test]
fn the_programs_of_the_gothic_run_at_every_size() {
    let file = gothic();
    for (face, x, y) in [(0, 14, 17), (1, 9, 300), (2, 256, 7)] {
        for glyph in 0..22291 {
            assert!(file.hinted(&file.faces[face], glyph, Ppem { wide: x, tall: y }).is_some(), "面 {face} のグリフ {glyph}");
        }
    }
    assert!(blank(&[], &[]).is_some());
    assert!(Machine::prepared(Program { functions: &[], prepare: &[], controls: &[], twilight: 0, storage: 0, set: Set::Drawn }, 0, Ppem { wide: 1, tall: 1 }, Raster::Bilevel).is_some());
    assert!(Machine::prepared(Program { functions: &[], prepare: &[], controls: &[0, 1], twilight: 0, storage: 0, set: Set::Drawn }, 0, Ppem { wide: 1, tall: 1 }, Raster::Bilevel).is_none());
    assert!(Machine::prepared(Program { functions: &[], prepare: &[], controls: &[], twilight: 0, storage: 0, set: Set::Drawn }, 64, Ppem { wide: 0, tall: 0 }, Raster::Bilevel).is_none());
}

/// prep の決まりは縦の大きさで変わり、17 画素までは先端も補い、64 画素までは先端を除いて補い、超えれば補わないこと。
/// 256 画素からはグリフの命令を実行せず、大きさを掛けただけの点が残ること。
#[test]
fn the_scan_control_follows_the_size() {
    let file = gothic();
    let at = |x, y| file.hinted(&file.faces[0], 16077, Ppem { wide: x, tall: y }).unwrap().dropout;
    assert_eq!([at(17, 17), at(40, 17), at(14, 18), at(64, 64), at(65, 65)], [Dropout::WithStubs, Dropout::WithStubs, Dropout::WithoutStubs, Dropout::WithoutStubs, Dropout::Off]);
    // SCANCTRL の条件: 上限より大きい縦 64 画素では補わず、測っていない条件のビットは断る。
    let scan = |low: u8, high: u8, kind: u8| blank(&[], &[0xB8, high, low, 0x85, 0xB0, kind, 0x8D]).unwrap().dropout();
    assert_eq!([scan(63, 1, 0), scan(64, 1, 0), scan(64, 0, 0), scan(64, 2, 0), scan(255, 1, 2)], [Some(Dropout::Off), Some(Dropout::WithStubs), Some(Dropout::Off), None, None]);
    let silent = blank(&[], &[0xB1, 1, 1, 0x8E]).unwrap().fit(&square(), [0, 40], &[0xFF]).unwrap();
    assert_eq!(silent[0][3], Point { x: 1280, y: 2560, on: true });
}

/// 積む語は符号付き、バイトは符号無しで、足りない列は断ること。
#[test]
fn the_pushed_words_are_signed() {
    let mut code = Code::new(&[2, 0xFF, 0xFE, 0x01, 0x00, 0xFF], Set::Drawn);
    assert_eq!(code.pushed(None, true), Some(vec![-2, 256]));
    assert_eq!(code.pushed(Some(1), false), Some(vec![255]));
    assert_eq!(code.pushed(Some(1), false), None);
}

/// 関数の本体は対の ENDF で終わり、積む値の中の ENDF の番号では終わらないこと。無い関数・深すぎる呼び出しは断ること。
#[test]
fn the_functions_end_at_their_own_mark() {
    // 関数 0: PUSHB 0x2D POP。続く関数 1: 横へ点 1 を 64 動かす。
    let functions = [0xB0, 0, 0x2C, 0xB0, 0x2D, 0x21, 0x2D, 0xB0, 1, 0x2C, 0x01, 0xB1, 1, 64, 0x38, 0x2D];
    assert_eq!(fitted(&functions, &[0xB1, 0, 1, 0x2B, 0x2B]).unwrap()[1], (64, 2560));
    // LOOPCALL: 3 回。
    assert_eq!(fitted(&functions, &[0xB1, 3, 1, 0x2A]).unwrap()[1], (192, 2560));
    assert_eq!(fitted(&functions, &[0xB0, 2, 0x2B]), None);
    assert_eq!(fitted(&[0xB0, 0, 0x2C, 0xB0, 0, 0x2B, 0x2D], &[0xB0, 0, 0x2B]), None);
    assert_eq!(fitted(&[0xB0, 0, 0x2C, 0x21], &[]), None);
}

/// IF は入れ子の ELSE と EIF を飛ばし、真の枝の後の ELSE は対の EIF まで飛ばすこと。
#[test]
fn the_branches_nest() {
    let shift = |condition: u8, inner: u8| {
        // IF { IF { +1 } ELSE { +2 } } ELSE { IF { +4 } ELSE { +8 } } を点 0 の縦に。
        let step = |by: u8| [0xB1, 0, by, 0x38];
        let nested = |yes: u8, no: u8| [&[0xB0, inner, 0x58][..], &step(yes), &[0x1B], &step(no), &[0x59]].concat();
        let code = [&[0x00, 0xB0, condition, 0x58][..], &nested(1, 2), &[0x1B], &nested(4, 8), &[0x59]].concat();
        fitted(&[], &code).unwrap()[0].1
    };
    assert_eq!([shift(1, 1), shift(1, 0), shift(0, 1), shift(0, 0)], [1, 2, 4, 8]);
    assert_eq!(fitted(&[], &[0xB0, 0, 0x58]), None);
}

/// 横の大きさが縦の半分なら、CVT は縦ではそのまま、横では半分に読め、書いた軸で読み戻すと同じ値になること。
#[test]
fn the_controls_stretch_with_the_axis() {
    // 点 0 の座標を CVT 0 (10 単位は縦で 640) にする。
    let set = |axis: u8| fitted(&[], &[axis, 0xB1, 0, 0, 0x45, 0x48]).unwrap()[0];
    assert_eq!((set(0x00), set(0x01)), ((0, 640), (320, 0)));
    // 横で CVT 1 に 7 を書いて読む。縦では 14。
    let write = |axis: u8| fitted(&[], &[0x01, 0xB1, 1, 7, 0x44, axis, 0xB1, 0, 1, 0x45, 0x48]).unwrap()[0];
    assert_eq!((write(0x01), write(0x00)), ((7, 0), (0, 14)));
    assert_eq!(fitted(&[], &[0xB0, 2, 0x45]), None);
}

/// 送り幅の両端は画素の境に丸めてから命令が動かし、輪郭の点の次の番号で引けること。前後の触った点の補間は両端に及ばないこと。
#[test]
fn the_advance_ends_move_with_the_instructions() {
    // em が 64 単位で横 32 画素: 1 単位は半画素。
    let advance = |sides: [i64; 2], code: &[u8]| {
        let mut machine = blank(&[], &[]).unwrap();
        machine.fit(&square(), sides, code).unwrap();
        machine.advance()
    };
    assert_eq!([advance([0, 40], &[]), advance([1, 40], &[]), advance([-1, 41], &[])], [Some(20), Some(19), Some(21)]);
    // 点 6 (終わりの点) を横へ 64 と 31 動かし、IUP[x]。
    assert_eq!([64, 31].map(|by| advance([0, 40], &[0x01, 0xB1, 6, by, 0x38, 0x31])), [Some(21), Some(20)]);
    assert_eq!(blank(&[], &[]).unwrap().advance(), None);
}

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

#[test]
fn the_compatible_ratio_is_one_for_equal_advances() {
    let size = Ppem { wide: 11, tall: 11 };
    assert_eq!(Compatible::linear(64, size, 64), Some(704));
    assert_eq!(Compatible::of(704, 11), Compatible::of(0, 3));
    assert_ne!(Compatible::of(704, 12), Compatible::of(704, 11));
}

#[test]
fn the_delta_functions_are_recognized_by_their_start() {
    assert!(subpixel::shifts_by_size(&[0x4B, 0x54, 0x58, 0x38, 0x59]));
    assert!(subpixel::shifts_by_size(&[0x4B, 0x53, 0x23, 0x4B, 0x51, 0x5A, 0x58, 0x38]));
    assert!(!subpixel::shifts_by_size(&[0x4B, 0x54, 0x58]));
}

proptest! {
    /// 大きさを掛けた送り幅は em の単位の幅に比例し、em の幅は大きさの画素の数になる。
    #[test]
    fn the_linear_advance_is_the_scaled_units(pixels in 1u32..200, upm in 16u16..4096) {
        let size = Ppem { wide: pixels, tall: pixels };
        prop_assert_eq!(Compatible::linear(i64::from(upm), size, upm), Some(i64::from(pixels).saturating_mul(64)));
        prop_assert_eq!(Compatible::linear(0, size, upm), Some(0));
    }

    /// 成分が最も近い単位の向きの長さは、ほぼ 1 であること。
    #[test]
    fn the_nearest_vectors_have_unit_length(dx in -1_000_000_i64..1_000_000, dy in -1_000_000_i64..1_000_000) {
        prop_assume!(dx != 0 || dy != 0);
        let unit = Vector::nearest_unit(dx, dy).unwrap();
        let length = unit.x.unsigned_abs().pow(2).saturating_add(unit.y.unsigned_abs().pow(2)).isqrt();
        prop_assert!(length.abs_diff(UNIT.unsigned_abs()) <= 1, "{unit:?}");
        prop_assert!(unit.x.signum().saturating_mul(dx.signum()) >= 0 && unit.y.signum().saturating_mul(dy.signum()) >= 0);
    }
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

#[test]
fn a_prep_can_turn_the_glyph_programs_off() {
    assert!(blank(&[], &[0xB1, 1, 1, 0x8E]).unwrap().inhibits_glyph_programs());
    assert!(!blank(&[], &[]).unwrap().inhibits_glyph_programs());
}

proptest! {
    #[test]
    fn a_set_flag_turns_the_glyph_programs_off(value: u8) {
        let prep = [0xB1, value, 1, 0x8E];
        prop_assert_eq!(blank(&[], &prep).unwrap().inhibits_glyph_programs(), value != 0);
    }
}
