use proptest::prelude::*;

use super::{Answer, KNOWN, answer};

proptest! {
    /// 値を返すのは確かめた名前だけで、番号の範囲の外は無い名前。
    #[test]
    fn only_measured_names_answer(name in prop_oneof![-5_i32..300, any::<i32>()]) {
        let known = KNOWN.iter().find(|(known, _)| i64::try_from(*known) == Ok(i64::from(name)));
        let expected = match known {
            Some((_, value)) => Answer::Value(*value),
            None if (1..=200).contains(&name) => Answer::Unmeasured,
            None => Answer::Unknown,
        };
        prop_assert_eq!(answer(name), expected);
    }
}
