//! 欄のアドレスの性質。

use proptest::prelude::*;

use super::{RecordAt, SectionAt, Shape};
use crate::word::Word;

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    /// 欄のアドレスから構造の先頭を引くと、どの先頭でも Windows の構造体の通りの位置になる。
    #[test]
    fn fields_follow_the_start(start in any::<u32>()) {
        let offsets = |word| {
            let shape = Shape::of(word);
            let SectionAt { lock_count, spin_count } = shape.section_at(start);
            let RecordAt { links, contentions } = shape.record_at(start);
            [lock_count, spin_count, links, contentions, shape.blink_at(start)].map(|at| at.wrapping_sub(start))
        };
        prop_assert_eq!(offsets(Word::Narrow), [4, 20, 8, 20, 4]);
        prop_assert_eq!(offsets(Word::Wide), [8, 32, 16, 36, 8]);
    }
}
