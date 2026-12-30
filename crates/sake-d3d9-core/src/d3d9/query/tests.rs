use proptest::prelude::*;

use super::{Asked, Clock, Counting, Query};

/// 実機 (guest/d3d9query.golden) が作れる種類の語と、答えのバイト数。
const KINDS: [(u32, u32); 6] = [(8, 4), (9, 4), (10, 8), (11, 4), (12, 8), (19, 20)];

/// 作れる種類の一つ。
fn kind() -> impl Strategy<Value = Asked> {
    prop::sample::select(KINDS.to_vec()).prop_filter_map("作れる種類", |(word, _)| Asked::from_word(word))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 並べた語だけが作れて、語に戻る。
    #[test]
    fn only_the_listed_words_make_queries(word in prop_oneof![0u32..32, any::<u32>()]) {
        let listed = KINDS.iter().find(|(known, _)| *known == word);
        let made = Asked::from_word(word);
        prop_assert_eq!(made.map(Asked::word), listed.map(|(known, _)| *known));
        prop_assert_eq!(made.map(Asked::size), listed.map(|(_, size)| *size));
    }

    /// 開閉の前は種類の大きさの 0xDD、閉じた後は八バイト。
    #[test]
    fn the_answer_has_the_reported_size(asked in kind(), now in any::<u64>(), frequency in any::<u64>(), drawn in any::<Option<u64>>()) {
        let mut query = Query::new(1, asked);
        prop_assert_eq!(query.answer(), Some(vec![0xDD; usize::try_from(asked.size())?]));
        query.issue(1, drawn, Clock { now, frequency });
        let value = match asked {
            Asked::Event => 1,
            Asked::Occlusion => drawn.map_or_else(u64::default, |count| count.rem_euclid(1 << 32)),
            Asked::Timestamp => now,
            Asked::Frequency => frequency,
            Asked::Disjoint | Asked::Pressure => 0,
        };
        prop_assert_eq!(query.answer(), Some(value.to_le_bytes().to_vec()));
    }

    /// 旗の列を当てた結果は、最後に効いた旗で決まる: 終わりの旗は閉じ、初めの旗だけなら開き、他は変えない。
    #[test]
    fn issuing_follows_the_flags(asked in kind(), calls in prop::collection::vec(0u32..8, 0..8)) {
        let mut query = Query::new(1, asked);
        let mut open = false;
        for flags in calls {
            let before = query.answer();
            let restart = asked == Asked::Occlusion && flags & 2 != 0;
            prop_assert_eq!(query.counting(flags), if restart { Counting::Restart } else { Counting::Untouched });
            prop_assert_eq!(Query::ends(flags), flags & 1 != 0);
            query.issue(flags, None, Clock { now: 5, frequency: 7 });
            match (flags & 1 != 0, flags & 2 != 0) {
                (true, _) => open = false,
                (false, true) => open = true,
                (false, false) => prop_assert_eq!(query.answer(), before),
            }
            prop_assert_eq!(query.answer().is_none(), open);
        }
    }
}
