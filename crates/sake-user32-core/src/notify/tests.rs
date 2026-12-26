use sake_ordered::BTreeMap;

use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};

use super::{Notify, Refusal, notify, timeout_flags_known};

/// Windows の記録の一行 (`sweep.w:` か `sweep.a:`) の、番号ごとの断りの最後のエラー。
fn measured(line: &str) -> BTreeMap<u32, u32> {
    let mut errors = BTreeMap::new();
    let record = include_str!("../../../../guest/wideclass.golden");
    let row = record.lines().find(|row| row.starts_with(line)).expect("記録の行");
    for field in row.split_whitespace().skip(1) {
        let (range, error) = field.split_once('=').expect("範囲と値");
        let (first, last) = range.split_once('-').expect("範囲");
        let hex = |text: &str| u32::from_str_radix(text.trim_start_matches("0x"), 16).expect("16 進");
        for number in hex(first)..=hex(last) {
            errors.insert(number, hex(error));
        }
    }
    errors
}

#[test]
fn every_measured_number_answers_as_windows_did() {
    /// 記録のゲストが呼ぶ前に置く最後のエラー (変わらなければこの値が残る)。
    const MARK: u32 = 1234;
    for line in ["sweep.w:", "sweep.a:"] {
        let errors = measured(line);
        for number in 0..0x400 {
            let expected = match errors.get(&number).copied() {
                None => Notify::Sends,
                Some(MARK) => Notify::FailsSilently,
                Some(1159) => Notify::Fails(Refusal::SyncOnly),
                Some(87) => Notify::Fails(Refusal::InvalidParameter),
                Some(487) => Notify::Fails(Refusal::InvalidAddress),
                Some(5) => Notify::Fails(Refusal::AccessDenied),
                Some(1400) => Notify::Fails(Refusal::InvalidWindowHandle),
                Some(other) => panic!("知らない最後のエラー {other}"),
            };
            assert_eq!(notify(number, true), expected, "{line} {number:#x}");
        }
    }
}

proptest! {
    #[test]
    fn user_messages_are_sent_with_any_lparam(number in 0x400u32.., null in any::<bool>()) {
        prop_assert_eq!(notify(number, null), Notify::Sends);
    }

    #[test]
    fn a_pointer_never_turns_a_refusal_into_a_send(number in 0u32..0x400) {
        let with_null = notify(number, true);
        let with_pointer = notify(number, false);
        prop_assert_eq!(with_null == Notify::Sends, with_pointer == Notify::Sends);
        prop_assert!(with_pointer == with_null || with_pointer == Notify::Unmeasured);
    }

    #[test]
    fn known_timeout_flags_are_the_three_that_were_measured(flags in any::<u32>()) {
        prop_assert_eq!(timeout_flags_known(flags), flags & !0xB == 0);
    }
}
