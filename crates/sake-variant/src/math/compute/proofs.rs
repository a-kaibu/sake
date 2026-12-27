//! 整数の答えの広げ方と、整数の商と余りの性質。Windows 実機との照合は guest/varadd.c と guest/varidiv.c の縦断試験。

use super::{BYTE, HUGE, LONG, Made, SHORT, Sum, divided, whole};
use super::super::grade::Grade;
use crate::Refused;

/// 任意の整数の種類。
fn grade() -> Grade {
    let grade = kani::any();
    kani::assume(grade <= Grade::Huge);
    grade
}

/// 答えの (種類, 符号つきの値)。
fn read(made: &Made) -> (u16, i64) {
    let kind = u16::from_le_bytes([made.head[0], made.head[1]]);
    let value = match made.data.len() {
        1 => i64::from(made.data[0]),
        2 => i64::from(i16::from_le_bytes([made.data[0], made.data[1]])),
        4 => i64::from(i32::from_le_bytes([made.data[0], made.data[1], made.data[2], made.data[3]])),
        _ => i64::from_le_bytes(core::array::from_fn(|at| made.data[at])),
    };
    (kind, value)
}

/// どの整数の種類のどの値でも、答えは値を保ち、入る一番狭い種類になる。VT_I8 の計算だけが VT_I8 で、他は VT_I4 まで。
#[kani::proof]
#[kani::unwind(9)]
fn oleaut_whole_widens() {
    let (grade, value): (Grade, i128) = (grade(), kani::any());
    let Some(made) = whole(grade, value) else {
        assert!(if grade == Grade::Huge { i64::try_from(value).is_err() } else { i32::try_from(value).is_err() });
        return;
    };
    let (kind, found) = read(&made);
    assert_eq!(i128::from(found), value);
    assert_eq!(kind == HUGE, grade == Grade::Huge);
    assert_eq!(kind == BYTE, grade == Grade::Byte && (0..=255).contains(&value));
    assert!(kind != LONG || grade == Grade::Long || i16::try_from(value).is_err());
    assert!(kind != SHORT || i16::try_from(value).is_ok());
}

/// 任意の 8 ビットの値と、0 と 64 ビットの両端の商と余りは、割られる数に戻り、余りは割る数より小さく、割られる数の符号を持つ。
#[kani::proof]
#[kani::unwind(9)]
fn oleaut_whole_quotients() {
    let (left, right): (i8, i8) = (kani::any(), kani::any());
    let (first, second) = (i64::from(left), i64::from(right));
    let grade = grade();
    let (quotient, rest) = (divided(Sum::Whole, grade, super::Division { left: first, right: second }), divided(Sum::Rest, grade, super::Division { left: first, right: second }));
    if right == 0 {
        assert_eq!((quotient, rest), (Err(Refused::DivideByZero), Err(Refused::DivideByZero)));
    } else {
        let (quotient, rest) = (read(&quotient.unwrap()).1, read(&rest.unwrap()).1);
        assert_eq!(quotient * second + rest, first);
        assert!(rest.abs() < second.abs());
        assert!(rest == 0 || (rest < 0) == (first < 0));
    }
    assert_eq!(divided(Sum::Whole, Grade::Huge, super::Division { left: i64::MIN, right: -1 }), Err(Refused::Overflow));
    assert_eq!(divided(Sum::Rest, Grade::Huge, super::Division { left: i64::MIN, right: -1 }).map(|made| read(&made)), Ok((HUGE, 0)));
}
