use proptest::prelude::*;

use super::Kept;

proptest! {
    /// 写しても、書いて読み直しても、入れた型でだけ同じ値が取り出せる。
    #[test]
    fn a_value_comes_back_only_as_its_type(value in any::<(u32, Option<u64>)>(), other in any::<(u32, Option<u64>)>()) {
        let kept = Kept::new(value);
        let reread = Kept::read::<(u32, Option<u64>)>(&kept.written()).expect("書いた形");
        prop_assert_eq!(&reread, &kept);
        prop_assert_eq!(kept == Kept::new(other), value == other);
        prop_assert_eq!(kept.clone().take::<u32>(), None);
        prop_assert_eq!(kept.clone().take::<(u32, Option<u64>)>(), Some(value));
        prop_assert_eq!(reread.take::<(u32, Option<u64>)>(), Some(value));
    }
}
