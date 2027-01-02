use proptest::prelude::*;

use super::{Answer, answer};

/// macOS 26 Intel で名前 -1 から 201 を順に引いた記録 (kikizake の mac/objc/limits.m)。値が -1 で errno が 0 の
/// 名前と、機械で答えの変わる名前 (57・58・200) は行が無い。
const RECORD: &str = include_str!("record.txt");

/// 記録の一行 `sysconf 名前 値 errno`。
fn recorded(name: i32) -> Option<(i64, u8)> {
    RECORD.lines().find_map(|line| {
        let mut words = line.split_ascii_whitespace().skip(1);
        let (at, value, error) = (words.next()?, words.next()?, words.next()?);
        (at.parse() == Ok(name)).then(|| (value.parse().unwrap_or(i64::MIN), error.parse().unwrap_or(u8::MAX)))
    })
}

#[test]
fn answers_as_recorded() {
    for name in -1_i32..=201 {
        if [57, 58, 200].contains(&name) {
            continue;
        }
        let expected = match recorded(name) {
            Some((_, 22)) => Answer::Unknown,
            // (記録の値は、記録した機械の記述子の上限)
            Some((_, 0)) if name == 5 || name == 26 => Answer::OpenFiles,
            Some((value, 0)) => Answer::Value(value.cast_unsigned()),
            Some(other) => panic!("sysconf {name}: {other:?}"),
            None => Answer::Unlimited,
        };
        assert_eq!(answer(name), expected, "sysconf {name}");
    }
}

#[test]
fn the_processors_are_the_one_that_runs() {
    assert_eq!(answer(57), Answer::Value(1));
    assert_eq!(answer(58), Answer::Value(1));
    assert_eq!(answer(200), Answer::Unmeasured);
}

proptest! {
    /// 番号の範囲の外は無い名前。
    #[test]
    fn outside_the_range_is_unknown(name in prop_oneof![i32::MIN..1, 201..i32::MAX]) {
        prop_assert_eq!(answer(name), Answer::Unknown);
    }
}
