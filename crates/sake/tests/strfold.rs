//! 大小を区別しない比べ方で同じとみなす字の表 (guest/strfold0.c から strfold7.c・guest/strkind.c)
//! と、前の字で変わる印 (guest/strmark.c) の、Windows 実機の出力の形を確かめる。

#[path = "../build/emit.rs"]
pub mod emit;

#[path = "../build/fold.rs"]
pub mod fold;

#[cfg(test)]
mod tables {
    use std::collections::BTreeMap;

    use sake_testkit::{
        STRFOLD0_GOLDEN, STRFOLD1_GOLDEN, STRFOLD2_GOLDEN, STRFOLD3_GOLDEN, STRFOLD4_GOLDEN, STRFOLD5_GOLDEN, STRFOLD6_GOLDEN, STRFOLD7_GOLDEN, STRKIND_GOLDEN, STRMARK_GOLDEN,
    };

    use super::fold;

    /// 日本語版 Windows (808) の仲間の出力。
    const JAPANESE: &str = include_str!("../../../guest/strfoldja.txt");

    /// golden の文字列。
    fn text(golden: &[u8]) -> &str {
        std::str::from_utf8(golden).expect("ASCII")
    }

    /// 英語版の仲間の出力の全体。
    fn western() -> String {
        [STRFOLD0_GOLDEN, STRFOLD1_GOLDEN, STRFOLD2_GOLDEN, STRFOLD3_GOLDEN, STRFOLD4_GOLDEN, STRFOLD5_GOLDEN, STRFOLD6_GOLDEN, STRFOLD7_GOLDEN].map(text).concat()
    }

    /// 測った出力からは表を作り、順でない行・自分より大きい仲間・知らない印・組の無い印・乱択で違いの出た出力は拒む。
    #[test]
    fn the_fold_table_refuses_outputs_that_are_not_the_measured_shape() {
        let kinds = text(STRKIND_GOLDEN);
        assert!(fold::generate(&western(), JAPANESE, kinds).is_ok());
        let refused = |western: &str, japanese: &str, kinds: &str, reason: &str| {
            let error = fold::generate(western, japanese, kinds).err();
            assert!(error.as_ref().is_some_and(|error| error.contains(reason)), "{reason}: {error:?}");
        };
        refused("0062-0062 =0061\r\n0062-0062 =0061\r\n", JAPANESE, kinds, "単位の順でない");
        refused("0061-0061 =0062\r\n", JAPANESE, kinds, "単位の順でない");
        refused(&western(), "0062-0061 =0001\r\n", kinds, "終わりが初めより前");
        refused(&western(), "0062-0062 0061\r\n", kinds, "= も + も無い");
        refused(&western(), JAPANESE, "kind\r\n0061-0061 q\r\n", "知らない印");
        refused(&western(), JAPANESE, "kind\r\n0061-0061 r\r\n", "知らない印か、組の無い印");
        refused(&western(), JAPANESE, &kinds.replacen("different=0x00000000", "different=0x00000001", 1), "乱択で違い");
    }

    /// 印の出力は、前の字ごとに 16 の印を一度ずつ書き、印の後ろに字が続いても変わらない (規則との照合は crate の
    /// win/shlwapi/find/tests.rs)。
    #[test]
    fn every_mark_is_measured_once_after_each_previous_letter() {
        let mut marks: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for line in text(STRMARK_GOLDEN).lines().filter(|line| !line.starts_with("after different")) {
            let (head, _) = line.split_once('=').expect("= がある");
            let (previous, group) = head.split_once(' ').expect("空白がある");
            marks.entry(previous).or_default().extend(group.split(','));
        }
        assert_eq!(marks.len(), 17 + 86 + 90 + 55);
        for (previous, mut group) in marks {
            group.sort_unstable();
            assert_eq!(group.join(" "), "2015 3005 3031 3032 3033 3034 3035 303b 309d 309e 30a0 30fc 30fd 30fe a015 ff70", "{previous}");
        }
        assert!(text(STRMARK_GOLDEN).lines().any(|line| line == "after different=0x00000000"));
    }
}
