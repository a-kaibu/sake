//! 命令の番号と計算の証明。

use super::op::{Binary, Flow, Op, Stacked, Unary};
use super::round::Round;
use super::{PIXEL, scaled};

/// 任意のバイトで、積む命令は仕様の範囲 (NPUSHB・NPUSHW・PUSHB・PUSHW) だけで、数と語の別が番号の通りであること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_bytecode_ops() {
    let byte: u8 = kani::any();
    let want = match byte {
        0x40 => Some((None, false)),
        0x41 => Some((None, true)),
        0xB0..=0xB7 => Some((Some(byte - 0xB0 + 1), false)),
        0xB8..=0xBF => Some((Some(byte - 0xB8 + 1), true)),
        _ => None,
    };
    let got = match Op::of(byte) {
        Some(Op::Flow(Flow::Push { count, wide })) => Some((count, wide)),
        _ => None,
    };
    assert_eq!(got, want);
}

/// 任意の 32 ビットの二つの値の計算が仕様の通りで、FLOOR と CEILING が 64 の倍数で元の値を挟むこと。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_bytecode_values() {
    let (a, b) = (i64::from(kani::any::<i32>()), i64::from(kani::any::<i32>()));
    let pair = Stacked { below: a, top: b };
    assert_eq!(Binary::AtMost.of(pair), Some(i64::from(a <= b)));
    assert_eq!(Binary::AtLeast.of(pair), Some(i64::from(a >= b)));
    assert_eq!(Binary::Equal.of(pair), Some(i64::from(a == b)));
    assert_eq!(Binary::Unequal.of(pair), Some(i64::from(a != b)));
    assert_eq!(Binary::Add.of(pair), Some(a + b));
    assert_eq!(Binary::Subtract.of(pair), Some(a - b));
    assert_eq!(Unary::Negate.of(a), Some(-a));
    let (floor, ceiling) = (Unary::Floor.of(a).unwrap(), Unary::Ceiling.of(a).unwrap());
    assert!(floor & (PIXEL - 1) == 0 && ceiling & (PIXEL - 1) == 0);
    assert!(floor <= a && a - floor < PIXEL && a <= ceiling && ceiling - a < PIXEL);
}

/// 任意の 16 ビットの em の単位の値と、256 画素までの大きさと、em の単位 256 と比の 1 で、答えが半分を上へ丸めた最も近い整数であること。
#[kani::proof]
#[kani::unwind(3)]
fn gdi_bytecode_scaled() {
    let value = i64::from(kani::any::<i16>());
    let by = i64::from(kani::any::<u8>()) * PIXEL;
    for over in [256, 65536] {
        let got = scaled(value, by, over).unwrap();
        let rest = 2 * (value * by - got * over);
        assert!(-over <= rest && rest < over);
    }
    assert_eq!(scaled(value, by, 0), None);
    assert_eq!(scaled(i64::MAX, 2, 1), None);
}

/// 任意の 16 ビットの距離を、画素と半画素の丸め方で丸めると、大きさは 64 (半画素の丸めは 32) の倍数の格子に乗り、動きは 1 画素以内で、
/// 0 でない距離の符号の反対は反対の値になること。
#[kani::proof]
#[kani::unwind(6)]
fn gdi_bytecode_rounding() {
    let distance = i64::from(kani::any::<i16>());
    for (round, step, shift) in [(Round::Grid, 64, 0), (Round::Half, 64, 32), (Round::Double, 32, 0), (Round::Down, 64, 0), (Round::Up, 64, 0)] {
        let got = round.of(distance).unwrap();
        assert!((got.unsigned_abs() + 64 - shift) % step == 0);
        assert!(got.abs_diff(distance) <= 64);
        // 距離 0 は正の側に丸める (中央への丸めは 32)。
        if distance != 0 {
            assert_eq!(round.of(-distance), Some(-got));
        }
    }
}
