//! 右から読む並びの試験。期待する値は Windows 実機 (guest/dwturn.golden) の出力の規則。

use proptest::prelude::*;

use super::{Side, depth, side_of, turned};
use super::super::wrap::Role;

/// 右から読む文章の空白は、字に挟まれれば左から、行の終わりと区切りの外では右から並ぶ。
#[test]
fn blanks_turn_outside_the_letters() {
    let shown = |text: &str, lines: &[usize]| {
        let clusters: Vec<(u32, Role)> = text.chars().map(|letter| (u32::from(letter), if letter == ' ' { Role::Space } else { Role::Plain })).collect();
        let turned = turned(&clusters, lines)?;
        Some((turned.iter().map(|turned| if *turned { 'r' } else { 'l' }).collect::<String>(), depth(&turned, lines)))
    };
    let made = |sides: &str, depth: u32| Some((sides.to_owned(), depth));
    assert_eq!(shown("a b\tc\td", &[7]), made("lllrlrl", 5));
    assert_eq!(shown("a b\t  c ", &[2, 7]), made("lrlrrrlr", 4));
    assert_eq!(shown(" a 1 2 ", &[7]), made("rlllllr", 3));
    assert_eq!(shown(" \na", &[2, 1]), made("rrl", 1));
    assert_eq!((shown("1a", &[2]), shown("a,b", &[3]), shown("\u{5d0}", &[1])), (None, None, None));
    assert_eq!(shown("", &[0]), made("", 1));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 深さは、行ごとに同じ向きの続く並びを数えた数の最大。
    #[test]
    fn depth_counts_the_runs(sides in prop::collection::vec(any::<bool>(), 0..12), cuts in prop::collection::vec(0usize..5, 0..4)) {
        let mut rest = &sides[..];
        let mut most = 1;
        for count in &cuts {
            let (line, after) = rest.split_at((*count).min(rest.len()));
            rest = after;
            most = most.max(u32::try_from(line.chunk_by(|a, b| a == b).count()).unwrap_or(u32::MAX));
        }
        prop_assert_eq!(depth(&sides, &cuts), most);
    }

    /// 字だけと空白の行では、字は左から、行の終わりの空白は右から並ぶ。
    #[test]
    fn letters_and_edge_blanks(text in "[a ]{0,10}") {
        let clusters: Vec<(u32, Role)> = text.chars().map(|letter| (u32::from(letter), if letter == ' ' { Role::Space } else { Role::Plain })).collect();
        let made = turned(&clusters, &[clusters.len()]).unwrap();
        let chars: Vec<char> = text.chars().collect();
        for (index, turned) in made.iter().enumerate() {
            let between = chars[..index].contains(&'a') && chars[index..].contains(&'a');
            prop_assert_eq!(*turned, !(chars[index] == 'a' || between), "{:?} {}", text, index);
        }
    }

    #[test]
    fn ascii_digits_are_digits_for_every_role(digit in 0x30_u32..=0x39) {
        prop_assert!(matches!(side_of(digit, Role::Space), Some(Side::Digit)));
    }

    #[test]
    fn a_level_follows_the_direction(turned in any::<Option<bool>>()) {
        prop_assert_eq!(crate::levels::level_of(turned), turned.map_or(0, |turned| 2_u32.saturating_sub(u32::from(turned))));
    }
}
