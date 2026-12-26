use super::{INVALID, Number, RANGE, read};

/// どの読み取り結果でも、`long` は符号の側の端に収まる値で、超えたときだけ端と `ERANGE`。
#[kani::proof]
fn signed_saturates() {
    let number = any_number();
    let value = number.signed();
    let limit: u64 = if number.negative { 1 << 63 } else { (1 << 63) - 1 };
    let over = number.over || number.magnitude > limit;
    let magnitude = if over { limit } else { number.magnitude };
    let expected = if number.negative { 0_u64.wrapping_sub(magnitude) } else { magnitude };
    assert_eq!(value.bits, expected);
    assert_eq!(value.errno, if over { Some(RANGE) } else if number.none { Some(INVALID) } else { None });
}

/// どの読み取り結果でも、`unsigned long` は超えたときだけ `ULONG_MAX` と `ERANGE` で、`-` は 2 の補数。
#[kani::proof]
fn unsigned_saturates() {
    let number = any_number();
    let value = number.unsigned();
    let expected = if number.over { u64::MAX } else if number.negative { 0_u64.wrapping_sub(number.magnitude) } else { number.magnitude };
    assert_eq!(value.bits, expected);
    assert_eq!(value.errno, if number.over { Some(RANGE) } else if number.none { Some(INVALID) } else { None });
}

fn any_number() -> Number {
    Number { magnitude: kani::any(), over: kani::any(), negative: kani::any(), end: kani::any(), none: kani::any() }
}

/// どの 4 バイトと基数でも止まらず、読み終える位置は文字列の中で、数が無ければ 0。
#[kani::proof]
#[kani::unwind(6)]
fn reading_stays_inside() {
    let text: [u8; 4] = kani::any();
    let base: i32 = kani::any();
    let number = read(&text, base);
    assert!(number.end <= text.len());
    assert!(!number.none || number.end == 0);
    assert!(number.none || number.end > 0);
}
