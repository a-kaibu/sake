//! 前処理の字句の切れ目と、`#if` の計算の性質。文の全体は Windows 実機の答え (guest/d3dpre*.golden) と照合する。

use super::condition::{Pair, Sides};
use super::scan::{Radix, escape, token, value};
use super::token::{Kind, sealed};

/// 長さ 4 までの全てのバイト列: 字句は 1 バイト以上で、列を超えない。種類は先頭のバイトで決まり、数と名前は記号と混ざらない。
/// 逆斜線の後ろも列を超えない。
#[kani::proof]
#[kani::unwind(8)]
fn d3dcompiler_preprocess_scan() {
    let bytes: [u8; 4] = kani::any();
    let len: usize = kani::any_where(|len| (1..=4).contains(len));
    let bytes = &bytes[..len];
    let (kind, size) = token(bytes);
    assert!(size >= 1 && size <= len);
    let first = bytes[0];
    match kind {
        Kind::Word => assert!(first.is_ascii_alphabetic() || first == b'_' || first == b':'),
        Kind::Integer => assert!(first.is_ascii_digit() || first == b'\''),
        Kind::Float => assert!(first.is_ascii_digit() || first == b'.'),
        Kind::Quote => assert!(first == b'\'' && size == len),
        Kind::Mark => assert!(!first.is_ascii_alphanumeric() && first != b'_' && size <= 3),
        Kind::String | Kind::Newline | Kind::End => unreachable!(),
    }
    let (_, size) = escape(bytes).unwrap();
    assert!(size >= 1 && size <= len);
}

/// 3 桁までの全ての整数の字句の値は、桁を 1 つずつ足した値。`#if` の計算は、0 で割るときだけ答えが無く、比べる計算の答えは 0 か 1。
#[kani::proof]
#[kani::unwind(8)]
fn d3dcompiler_preprocess_values() {
    let digits: [u8; 3] = kani::any();
    kani::assume(digits.iter().all(u8::is_ascii_digit));
    let found = value(&digits);
    let each = digits.map(|digit| u64::from(digit - b'0'));
    let octal = digits[0] == b'0' && digits.iter().all(|digit| *digit < b'8') && digits != *b"000";
    if octal {
        assert!(found.radix == Radix::Octal && found.unsigned && found.value == each[1] * 8 + each[2]);
    } else if digits[0] != b'0' {
        assert!(found.radix == Radix::Decimal && !found.unsigned && found.value == each[0] * 100 + each[1] * 10 + each[2]);
    }
    assert!(!found.over);
    let (left, right): (u32, u32) = (kani::any(), kani::any());
    for (mark, compares) in [(&b"/"[..], false), (b"-", false), (b"&&", true), (b"||", true), (b"<", true), (b">=", true)] {
        let answer = Pair::new(mark).unwrap().apply(Sides { left, right });
        assert_eq!(answer.is_none(), mark == b"/" && right == 0);
        assert!(!compares || answer.unwrap() <= 1);
    }
}

/// 長さ 4 の全てのバイト列: 前はそのままで、最後に 0 が 1 つ付く。
#[kani::proof]
#[kani::unwind(6)]
fn d3dcompiler_preprocess_sealed() {
    let bytes: [u8; 4] = kani::any();
    let kept = sealed(&bytes);
    assert!(kept.len() == 5 && kept[..4] == bytes && kept[4] == 0);
}
