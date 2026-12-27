//! 部分文字列を探す関数の比べ方の表 (guest/strfold0.c から strfold7.c・strsame.c・strkind.c) と、前の字で変わる印
//! (guest/strmark.c・strmarkc.c) の、Windows 実機の出力の形を確かめる。

#[path = "../build/fold.rs"]
pub mod fold;

#[cfg(test)]
mod tables {
    use sake_ordered::BTreeMap;

    const STRFOLD0_GOLDEN: &str = include_str!("../../../guest/strfold0.golden");
    const STRFOLD1_GOLDEN: &str = include_str!("../../../guest/strfold1.golden");
    const STRFOLD2_GOLDEN: &str = include_str!("../../../guest/strfold2.golden");
    const STRFOLD3_GOLDEN: &str = include_str!("../../../guest/strfold3.golden");
    const STRFOLD4_GOLDEN: &str = include_str!("../../../guest/strfold4.golden");
    const STRFOLD5_GOLDEN: &str = include_str!("../../../guest/strfold5.golden");
    const STRFOLD6_GOLDEN: &str = include_str!("../../../guest/strfold6.golden");
    const STRFOLD7_GOLDEN: &str = include_str!("../../../guest/strfold7.golden");
    const STRKIND_GOLDEN: &str = include_str!("../../../guest/strkind.golden");
    const STRMARKC_GOLDEN: &str = include_str!("../../../guest/strmarkc.golden");
    const STRMARK_GOLDEN: &str = include_str!("../../../guest/strmark.golden");
    const STRSAME_GOLDEN: &str = include_str!("../../../guest/strsame.golden");

    use super::fold;

    /// 日本語版 Windows (808) の出力。
    const JAPANESE: fold::Measured<'static> = fold::Measured {
        folded: include_str!("../../../guest/strfoldja.txt"),
        same: include_str!("../../../guest/strsameja.txt"),
        kinds: include_str!("../../../guest/strkindja.txt"),
    };

    /// 英語版の仲間の出力の全体。
    fn western() -> String {
        [STRFOLD0_GOLDEN, STRFOLD1_GOLDEN, STRFOLD2_GOLDEN, STRFOLD3_GOLDEN, STRFOLD4_GOLDEN, STRFOLD5_GOLDEN, STRFOLD6_GOLDEN, STRFOLD7_GOLDEN].concat()
    }

    /// 測った出力からは表を作り、順でない行・自分より大きい仲間・知らない印・組の無い印・乱択で違いの出た出力は、どの版のどの出力でも
    /// 拒む。
    #[test]
    fn the_fold_table_refuses_outputs_that_are_not_the_measured_shape() {
        let folded = western();
        let measured = fold::Measured { folded: &folded, same: STRSAME_GOLDEN, kinds: STRKIND_GOLDEN };
        assert!(fold::generate(measured, JAPANESE).is_ok());
        let refused = |broken: fold::Measured<'_>, reason: &str| {
            for (western, japanese) in [(broken, JAPANESE), (measured, broken)] {
                let error = fold::generate(western, japanese).err();
                assert!(error.as_ref().is_some_and(|error| error.contains(reason)), "{reason}: {error:?}");
            }
        };
        refused(fold::Measured { folded: "0062-0062 =0061\r\n0062-0062 =0061\r\n", ..measured }, "単位の順でない");
        refused(fold::Measured { folded: "0061-0061 =0062\r\n", ..measured }, "単位の順でない");
        refused(fold::Measured { folded: "0062-0061 =0001\r\n", ..measured }, "終わりが初めより前");
        refused(fold::Measured { folded: "0062-0062 0061\r\n", ..measured }, "= も + も無い");
        refused(fold::Measured { same: "class\r\n", ..measured }, "確かめていない");
        refused(fold::Measured { same: &measured.same.replacen("different=0x00000000", "different=0x00000001", 1), ..measured }, "確かめていない");
        refused(fold::Measured { kinds: "kind\r\n0061-0061 q\r\ndifferent=0x00000000\r\n", ..measured }, "知らない印");
        refused(fold::Measured { kinds: "kind\r\n0061-0061 r\r\ndifferent=0x00000000\r\n", ..measured }, "組の無い印");
        refused(fold::Measured { kinds: &measured.kinds.replacen("different=0x00000000", "different=0x00000001", 1), ..measured }, "確かめていない");
    }

    /// 印の出力は、前の字ごとに 16 の印を一度ずつ書き、印の後ろに字が続いても変わらない (規則との照合は crate の
    /// src/find/tests.rs)。
    #[test]
    fn every_mark_is_measured_once_after_each_previous_letter() {
        for golden in [STRMARK_GOLDEN, STRMARKC_GOLDEN] {
            let mut marks: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
            for line in golden.lines().filter(|line| !line.starts_with("after different")) {
                let (head, _) = line.split_once('=').expect("= がある");
                let (previous, group) = head.split_once(' ').expect("空白がある");
                marks.entry(previous).or_default().extend(group.split(','));
            }
            assert_eq!(marks.len(), 17 + 86 + 90 + 55);
            for (previous, mut group) in marks {
                group.sort_unstable();
                assert_eq!(group.join(" "), "2015 3005 3031 3032 3033 3034 3035 303b 309d 309e 30a0 30fc 30fd 30fe a015 ff70", "{previous}");
            }
            assert!(golden.lines().any(|line| line == "after different=0x00000000"));
        }
    }
}
