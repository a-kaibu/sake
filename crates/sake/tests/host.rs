//! ホストとの境界の値 (`host`) の性質: 記憶域の失敗の番号は往復し、境界が出していない番号は
//! 戻らない。道筋の畳みは ASCII の大文字と小文字だけを除き、冪等である。転送の続きは
//! 運んだバイト数を足し合わせた位置から始まる。実行の識別は 1 から順に、二度と同じ値を返さない。

#[cfg(test)]
mod host {
    use std::collections::BTreeSet;

    use kome::{HostError, InstanceId};
    use proptest::prelude::*;
    use sake::host::{FileToken, HostPath, Payload, Runs, StorageError, Transfer};

    #[test]
    fn storage_errors_round_trip_their_codes() {
        let codes: BTreeSet<u32> = StorageError::ALL.iter().map(|error| error.code().get()).collect();
        assert_eq!(codes.len(), StorageError::ALL.len(), "番号は失敗ごとに違う");
        for error in StorageError::ALL {
            assert_eq!(StorageError::from_code(error.code()), Some(error));
        }
    }

    fn part() -> impl Strategy<Value = String> {
        "[A-Za-z0-9._ \u{e9}\u{c9}\u{3042}]{0,8}"
    }

    fn transfer() -> impl Strategy<Value = Transfer> {
        prop_oneof![
            (any::<u64>(), any::<u32>()).prop_map(|(offset, len)| Transfer::Read { file: FileToken(1), offset, len }),
            (any::<u64>(), prop::collection::vec(any::<u8>(), 0..48)).prop_map(|(offset, data)| Transfer::Write { file: FileToken(1), offset, data: Payload::new(data) }),
        ]
    }

    /// 転送の長さ。
    fn length(transfer: &Transfer) -> u64 {
        match transfer {
            Transfer::Read { len, .. } => u64::from(*len),
            Transfer::Write { data, .. } => u64::try_from(data.bytes().len()).unwrap_or(u64::MAX),
        }
    }

    fn offset(transfer: &Transfer) -> u64 {
        match transfer {
            Transfer::Read { offset, .. } | Transfer::Write { offset, .. } => *offset,
        }
    }

    proptest! {
        #[test]
        fn unknown_codes_do_not_come_back(code in any::<u32>()) {
            let known = StorageError::ALL.iter().any(|error| error.code().get() == code);
            prop_assert_eq!(StorageError::from_code(HostError::new(code)).is_some(), known);
        }

        #[test]
        fn folding_ignores_case_like_windows(parts in prop::collection::vec(part(), 0..5)) {
            let path = HostPath::new(parts.clone());
            let folded = path.folded();
            prop_assert_eq!(folded.folded(), folded.clone(), "冪等");
            prop_assert_eq!(folded.parts().len(), parts.len());
            let upper = HostPath::new(parts.iter().map(|part| part.to_ascii_uppercase()).collect());
            prop_assert_eq!(upper.folded(), folded.clone(), "ASCII の大文字と小文字は同じ");
            let lower = HostPath::new(parts.iter().map(|part| part.to_ascii_lowercase()).collect());
            prop_assert_eq!(lower.folded(), folded.clone(), "ASCII の大文字と小文字は同じ");
            prop_assert_eq!(path.parts(), parts.as_slice());
        }

        #[test]
        fn a_continuation_starts_where_the_moved_bytes_end(transfer in transfer(), first in 0u64..64, second in 0u64..64) {
            prop_assert_eq!(transfer.after(0), Some(transfer.clone()));
            match transfer.after(first) {
                Some(rest) => {
                    prop_assert!(first <= length(&transfer));
                    prop_assert_eq!(offset(&rest), offset(&transfer).wrapping_add(first));
                    prop_assert_eq!(length(&rest), length(&transfer).wrapping_sub(first));
                    prop_assert_eq!(rest.after(second), first.checked_add(second).and_then(|both| transfer.after(both)));
                    // 続きの内容は、元の内容の運んだ後の部分。
                    if let (Transfer::Write { data: whole, .. }, Transfer::Write { data: tail, .. }) = (&transfer, &rest) {
                        prop_assert_eq!(Some(tail.bytes()), whole.bytes().get(usize::try_from(first).unwrap_or(usize::MAX)..));
                    }
                }
                None => prop_assert!(first > length(&transfer) || offset(&transfer).checked_add(first).is_none()),
            }
        }

        #[test]
        fn runs_never_repeat(count in 1usize..200) {
            let mut runs = Runs::default();
            let got: Vec<InstanceId> = (0..count).map(|_| runs.next()).collect();
            let expected: Vec<InstanceId> = (1..=u64::try_from(count).unwrap_or(u64::MAX)).map(InstanceId::new).collect();
            prop_assert_eq!(got, expected);
        }
    }
}
