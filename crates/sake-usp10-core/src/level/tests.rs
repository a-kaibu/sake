//! 数字の扱いの試験。

use proptest::prelude::*;

use crate::kinds::{Kind, Way, kind_of};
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

/// 種類の揃った文字の並び。
fn kinds() -> impl Strategy<Value = Vec<Kind>> {
    let units: Vec<Kind> = "A1$%+-.,\n\t\u{1} ".encode_utf16().filter_map(kind_of).collect();
    proptest::collection::vec(proptest::sample::select(units), 0..14)
}

/// 同じ種類の続きごとに、前後の種類と長さから、数字に替わるかを決め直した並び。
fn joined(ways: &[Way], sign: Way, joins: impl Fn(Option<Way>, Option<Way>, usize) -> bool) -> Vec<Way> {
    let runs: Vec<&[Way]> = ways.chunk_by(|one, next| one == next).collect();
    let end = |run: Option<&&[Way]>| run.and_then(|run| run.first()).copied();
    let mut made = Vec::new();
    for (at, run) in runs.iter().enumerate() {
        let (before, after) = (end(at.checked_sub(1).and_then(|at| runs.get(at))), end(runs.get(at.strict_add(1))));
        let digits = run.first() == Some(&sign) && joins(before, after, run.len());
        made.extend(run.iter().map(|way| if digits { Way::Digit } else { *way }));
    }
    made
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// 見えない文字と区切りは無いものとして、一つの小数点、挟まれた符号、隣の単位の順に数字へ加わる (双方向の規則 W4 と W5)。
    #[test]
    fn digits_follow_the_bidirectional_rules(kinds in kinds()) {
        let digit = Some(Way::Digit);
        let shown = |kind: &Kind| !matches!(kind.way, Way::Silent | Way::Segment);
        let ways: Vec<Way> = kinds.iter().filter(|kind| shown(kind)).map(|kind| kind.way).collect();
        let ways = joined(&ways, Way::Separator, |before, after, count| before == digit && after == digit && count == 1);
        let ways = joined(&ways, Way::Sign, |before, after, _| before == digit && after == digit);
        let ways = joined(&ways, Way::Terminator, |before, after, _| before == digit || after == digit);
        let mut found = ways.iter();
        let expected: Vec<bool> = kinds.iter().map(|kind| shown(kind) && found.next() == Some(&Way::Digit)).collect();
        prop_assert_eq!(numeric(&kinds), expected);
    }

    /// 文字の後ろかどうかは、手前 (自分を含む) の最も近い文字・段落の区切り・制御文字のどれかで決まる。
    #[test]
    fn the_nearest_strong_unit_decides(kinds in kinds()) {
        let expected: Vec<bool> = (0..kinds.len())
            .map(|at| kinds[..=at].iter().rfind(|kind| matches!(kind.way, Way::Letter | Way::Paragraph | Way::Silent)).is_some_and(|kind| kind.way == Way::Letter))
            .collect();
        prop_assert_eq!(after_letters(&kinds), expected);
    }
}
