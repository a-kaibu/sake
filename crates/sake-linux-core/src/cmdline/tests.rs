use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 少しずつ読んでつないだものは、引数の並び (題に書き換えていれば、最初の 0 まで)。
    #[test]
    fn arguments_are_read_in_pieces(area in prop::collection::vec(prop_oneof![Just(0_u8), Just(b'a')], 0..40), arguments in 0_usize..48, count in 1_u64..9) {
        let mut read = Vec::new();
        loop {
            let next = piece(&area, arguments, Part { at: u64::try_from(read.len()).unwrap(), count });
            if next.is_empty() {
                break;
            }
            prop_assert!(u64::try_from(next.len()).unwrap() <= count);
            read.extend_from_slice(next);
        }
        let overwritten = arguments >= 1 && arguments <= area.len() && area[arguments.saturating_sub(1)] != 0;
        let expected: Vec<u8> = if overwritten {
            let text: Vec<u8> = area.iter().copied().take_while(|byte| *byte != 0).collect();
            area.iter().copied().take(text.len().saturating_add(1)).collect()
        } else {
            area.iter().copied().take(arguments).collect()
        };
        prop_assert_eq!(read, expected);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 少しずつ読んでつないだ環境の並びは、引数の並びより後ろ。
    #[test]
    fn the_environment_follows_the_arguments(area in prop::collection::vec(any::<u8>(), 0..40), arguments in 0_usize..48, count in 1_u64..9) {
        let mut read = Vec::new();
        loop {
            let next = environment(&area, arguments, Part { at: u64::try_from(read.len()).unwrap(), count });
            if next.is_empty() {
                break;
            }
            prop_assert!(u64::try_from(next.len()).unwrap() <= count);
            read.extend_from_slice(next);
        }
        let expected: Vec<u8> = area.iter().copied().skip(arguments).collect();
        prop_assert_eq!(read, expected);
    }
}

/// 題は一ページまで。
#[test]
fn a_title_is_at_most_a_page() {
    let area = vec![b'a'; 5000];
    assert_eq!(piece(&area, 10, Part { at: 0, count: u64::MAX }).len(), 4096);
    assert_eq!(piece(&area, 10, Part { at: u64::MAX, count: 1 }), b"");
}
