//! 命令の番号と計算の証明。

use super::op::{Binary, Op, Unary};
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
        Some(Op::Push { count, wide }) => Some((count, wide)),
        _ => None,
    };
    assert_eq!(got, want);
}

/// 任意の 32 ビットの二つの値の計算が仕様の通りで、FLOOR と CEILING が 64 の倍数で元の値を挟むこと。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_bytecode_values() {
    let (a, b) = (i64::from(kani::any::<i32>()), i64::from(kani::any::<i32>()));
    assert_eq!(Binary::AtMost.of(a, b), Some(i64::from(a <= b)));
    assert_eq!(Binary::AtLeast.of(a, b), Some(i64::from(a >= b)));
    assert_eq!(Binary::Equal.of(a, b), Some(i64::from(a == b)));
    assert_eq!(Binary::Unequal.of(a, b), Some(i64::from(a != b)));
    assert_eq!(Binary::Add.of(a, b), Some(a + b));
    assert_eq!(Binary::Subtract.of(a, b), Some(a - b));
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
