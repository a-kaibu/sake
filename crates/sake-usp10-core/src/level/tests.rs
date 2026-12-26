//! 数字の扱いの試験。

use crate::kinds::kind_of;
use super::{after_letters, numeric};

/// 真の文字を `1`、他を `0` にした並び。
fn marks(flags: &[bool]) -> String {
    flags.iter().map(|flag| if *flag { '1' } else { '0' }).collect()
}

/// 記号は隣の数字と一つになり、見えない制御文字と部分の区切りは飛ばし、段落の区切りは飛ばさない。
#[test]
fn signs_join_the_digits_beside_them() {
    let kinds = |text: &str| text.encode_utf16().map(kind_of).collect::<Option<Vec<_>>>().expect("測った文字");
    for (text, digits, letters) in [
        ("1.2", "111", "000"),
        ("1..2", "1001", "0000"),
        ("1++2", "1111", "0000"),
        ("1+.2", "1001", "0000"),
        ("A$$1%", "01111", "11111"),
        ("$\u{1}1", "101", "000"),
        ("$\t1", "101", "000"),
        ("$\n1", "001", "000"),
        ("A\n1 A", "00100", "10001"),
        ("- 1", "001", "000"),
    ] {
        assert_eq!((marks(&numeric(&kinds(text))), marks(&after_letters(&kinds(text)))), (digits.to_owned(), letters.to_owned()), "{text:?}");
    }
}
