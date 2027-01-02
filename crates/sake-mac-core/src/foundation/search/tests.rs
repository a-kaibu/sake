//! 文字列の探し方の試験。

use proptest::prelude::*;

use crate::foundation::string;

use super::{Anchoring, Direction, Folding, Options, matches};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// 実機の記録の、探し方ごとの置き換えと範囲の行。
const RECORD: &str = include_str!("../../../../../guest/mac/golden/appkit-string.stdout");

/// 記録の源の、同じ順の組と選び方。
const PARTS: [[&str; 3]; 9] = [
    ["aaaa", "aa", "b"], ["aaaaa", "aa", "b"], ["abcABCabc", "abc", "z"], ["banana", "a", "aa"], ["banana", "x", "y"],
    ["banana", "", "y"], ["", "a", "b"], ["banana", "na", ""], ["Àbà", "à", "!"],
];
const WAYS: [u64; 8] = [0, 1, 4, 5, 8, 9, 12, 2];

#[test]
fn found_as_recorded() {
    let mut lines = RECORD.lines().filter(|line| line.starts_with("find "));
    for (at, [subject, part, other]) in PARTS.iter().enumerate() {
        for way in WAYS {
            let found = matches(&units(subject), &units(part), Options::from_bits(way).unwrap()).unwrap();
            let mut replaced = units(subject);
            let mut places = found.clone();
            places.sort_unstable();
            for place in places.iter().rev() {
                replaced.splice(*place..place.checked_add(units(part).len()).unwrap(), units(other));
            }
            let (location, length) = found.first().map_or((i64::MAX.cast_unsigned(), 0), |place| (u64::try_from(*place).unwrap(), units(part).len()));
            let line = format!("find {at} {way}: {} [{}] at {location} {length}", found.len(), string::utf8(&replaced).and_then(|bytes| String::from_utf8(bytes).ok()).unwrap());
            assert_eq!(lines.next(), Some(line.as_str()));
        }
    }
    assert_eq!(lines.next(), None);
    assert_eq!(Options::from_bits(16), None);
}

proptest! {
    #[test]
    fn matches_are_those_of_the_slow_search(haystack in "[abAB]{0,12}", needle in "[abAB]{0,3}", bits in 0_u64..16) {
        let options = Options::from_bits(bits).unwrap();
        let fold = |text: &str| if options.folding == Folding::Insensitive { text.to_ascii_lowercase() } else { text.to_owned() };
        let (subject, part) = (fold(&haystack), fold(&needle));
        // (モデル: 標準の探し方。端に付くものは、端から一つずつ外す)
        let expected: Vec<usize> = if part.is_empty() {
            Vec::new()
        } else {
            match (options.direction, options.anchoring) {
                (Direction::Forwards, Anchoring::Anywhere) => subject.match_indices(&part).map(|(at, _)| at).collect(),
                (Direction::Backwards, Anchoring::Anywhere) => subject.rmatch_indices(&part).map(|(at, _)| at).collect(),
                (Direction::Forwards, Anchoring::Anchored) => {
                    let mut rest = subject.as_str();
                    std::iter::from_fn(|| {
                        let at = subject.len().checked_sub(rest.len())?;
                        rest = rest.strip_prefix(&part)?;
                        Some(at)
                    }).collect()
                }
                (Direction::Backwards, Anchoring::Anchored) => {
                    let mut rest = subject.as_str();
                    std::iter::from_fn(|| {
                        rest = rest.strip_suffix(&part)?;
                        Some(rest.len())
                    }).collect()
                }
            }
        };
        prop_assert_eq!(matches(&units(&haystack), &units(&needle), options), Some(expected));
    }
}
