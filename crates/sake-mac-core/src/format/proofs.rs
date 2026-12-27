use super::spec::size;
use super::{Flags, LIMIT, Length, Reader, Unformatted, sign};

fn any_length() -> Length {
    match kani::any::<u8>() % 4 {
        0 => Length::Char,
        1 => Length::Short,
        2 => Length::Int,
        _ => Length::Long,
    }
}

/// どの値と長さでも、符号無しは下のビットで、符号付きはそれを 2 の補数で読んだ値。
#[kani::proof]
fn a_length_reads_the_low_bits() {
    let (length, value): (Length, u64) = (any_length(), kani::any());
    let bits = length.bits();
    let low = if bits == 64 { value } else { value & ((1 << bits) - 1) };
    assert_eq!(length.unsigned(value), low);
    let negative = low >> (bits - 1) != 0;
    let expected = if negative && bits < 64 { i128::from(low) - (1_i128 << bits) } else { i128::from(low.cast_signed()) };
    assert_eq!(i128::from(length.signed(value)), expected);
}

/// 符号の前置きは、負なら `-`、そうでなければ旗の `+`、次に空白。
#[kani::proof]
fn the_sign_follows_the_flags() {
    let flags = Flags { left: kani::any(), plus: kani::any(), space: kani::any(), alternate: kani::any(), zero: kani::any() };
    let negative: bool = kani::any();
    let prefix = sign(flags, negative);
    assert_eq!(prefix == b"-", negative);
    assert_eq!(prefix == b"+", !negative && flags.plus);
    assert_eq!(prefix == b" ", !negative && !flags.plus && flags.space);
}

/// 欄の長さは [`LIMIT`] までしか通らない。
#[kani::proof]
fn sizes_stop_at_the_limit() {
    let value: u64 = kani::any();
    match size(value) {
        Ok(size) => assert!(size <= LIMIT && u64::try_from(size) == Ok(value)),
        Err(error) => assert!(error == Unformatted::Long && value > LIMIT as u64),
    }
}

/// どの 8 バイトでも、数の読み取りは数字の列の後ろで止まり、[`LIMIT`] を超える数は断る。
#[kani::proof]
#[kani::unwind(10)]
fn a_number_stops_after_its_digits() {
    let text: [u8; 8] = kani::any();
    let mut reader = Reader { format: &text, at: 0 };
    let found = reader.number();
    assert!(reader.at <= text.len());
    match found {
        Ok(value) => {
            assert!(value <= LIMIT);
            assert!(reader.peek().is_none_or(|byte| !byte.is_ascii_digit()));
        }
        Err(error) => assert!(error == Unformatted::Long && reader.at >= 7),
    }
}
