use proptest::prelude::*;

use super::{Draw, column, columns, uniform};

#[test]
fn a_table_has_the_recorded_sizes() {
    let made = [0, 1, 2, 7, 97, 1000, -1, -100].map(columns);
    assert_eq!(made, [Some(97), Some(1), Some(2), Some(7), Some(97), Some(1000), None, None]);
}

#[test]
fn keys_go_to_the_recorded_columns() {
    let keys: [&[u8]; 14] = [b"", b"a", b"b", b"ab", b"ba", b"abc", b"hello", b"Hello", b"a much longer key that keeps going and going and going", &[b'z'; 40], b"\xe3\x81\x82", b"\x80", b"\xff\xff\xff", b"path/to/a/file.txt"];
    assert_eq!(keys.map(|key| column(key, 97).unwrap()), [0, 0, 1, 96, 5, 94, 77, 72, 70, 96, 40, 31, 86, 39]);
    assert_eq!(keys.map(|key| column(key, 7).unwrap()), [0, 6, 0, 4, 3, 1, 6, 3, 6, 6, 6, 2, 2, 6]);
}

/// 長い鍵 (32 ビットの値が溢れる) の記録。
const LONG: &str = include_str!("../../../../guest/mac/golden/strhash-long.stdout");

#[test]
fn long_keys_go_to_the_recorded_columns() {
    let mut seen = 0;
    for line in LONG.lines().filter_map(|line| line.strip_prefix("key ")) {
        let words: Vec<u32> = line.split(' ').filter_map(|word| word.parse().ok()).collect();
        let (kind, length, place) = (words[0], words[1], words[2]);
        let key: Vec<u8> = (0..length).map(|at| match kind {
            0 => b'a',
            1 => 0xFF,
            _ => u8::try_from(33 + at * 7 % 90).unwrap(),
        }).collect();
        assert_eq!(column(&key, 97), Some(place), "{line}");
        seen += 1;
    }
    assert_eq!(seen, 30);
}

proptest! {
    #[test]
    fn every_answer_comes_from_as_many_draws(bound in 2_u32..2000) {
        // (捨てる数は、残りが `bound` の倍数になる最も小さい数)
        let all = 1_u64 << 32;
        let spare = u32::try_from(all.checked_rem(u64::from(bound)).unwrap()).unwrap();
        let below = uniform(Draw { bound, drawn: spare.saturating_sub(1) });
        prop_assert!(spare == 0 || below.is_none());
        prop_assert_eq!(uniform(Draw { bound, drawn: spare }), spare.checked_rem(bound));
        prop_assert_eq!(all.saturating_sub(u64::from(spare)).checked_rem(u64::from(bound)), Some(0));
    }

    #[test]
    fn a_column_is_inside_the_table(key in proptest::collection::vec(any::<u8>(), 0..80), size in any::<i32>()) {
        let Some(made) = columns(size) else {
            prop_assert!(size < 0);
            return Ok(());
        };
        prop_assert!(made > 0 && (size == 0 || u32::try_from(size) == Ok(made)));
        prop_assert!(column(&key, made).is_some_and(|column| column < made));
    }
}
