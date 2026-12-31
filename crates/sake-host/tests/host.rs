//! ホストとの境界の値 (`host`) の性質: 記憶域の失敗の番号は往復し、境界が出していない番号は
//! 戻らない。道筋の畳みは Windows 実機の大文字の表で写し、冪等である。転送の続きは
//! 運んだバイト数を足し合わせた位置から始まる。実行の識別は 1 から順に、二度と同じ値を返さない。

#[cfg(test)]
mod host {
    use sake_ordered::BTreeSet;

    use kome::{HostError, InstanceId};
    use proptest::prelude::*;
    use sake_host::{fold_code_point, fold_name, fold_unit, FileToken, HostPath, Payload, Runs, StorageError, Transfer};
    use sake_text::Wtf8;

    #[test]
    fn storage_errors_round_trip_their_codes() {
        let codes: BTreeSet<u32> = StorageError::ALL.iter().map(|error| error.code().get()).collect();
        assert_eq!(codes.len(), StorageError::ALL.len(), "番号は失敗ごとに違う");
        for error in StorageError::ALL {
            assert_eq!(StorageError::from_code(error.code()), Some(error));
        }
    }

    /// Windows 実機の LCMAP_UPPERCASE の表 (guest/casemap.golden の upper.AAAA=BBBB。載らない単位は変わらない)。
    fn measured_upper() -> Vec<u16> {
        let mut table: Vec<u16> = (0..=u16::MAX).collect();
        for line in include_str!("../../../guest/casemap.golden").lines() {
            let Some((from, to)) = line.strip_prefix("upper.").and_then(|rest| rest.split_once('=')) else { continue };
            let (Ok(from), Ok(to)) = (u16::from_str_radix(from, 16), u16::from_str_radix(to, 16)) else { panic!("読めない行: {line}") };
            if let Some(slot) = table.get_mut(usize::from(from)) {
                *slot = to;
            }
        }
        table
    }

    /// NTFS の名前の照合は全ての UTF-16 単位を測った大文字の表で写す (Unicode の畳み方ではない。
    /// guest/namecase.golden が Windows 実機での名前の同一視を確かめる)。写しは冪等。
    #[test]
    fn folding_follows_the_measured_upper_table() {
        let upper = measured_upper();
        for (unit, want) in (0..=u16::MAX).zip(upper.iter().copied()) {
            assert_eq!(fold_unit(unit), want, "{unit:04X}");
            assert_eq!(fold_unit(want), want, "{unit:04X} の写しは冪等");
        }
        assert_ne!(fold_unit(0x212A), fold_unit(u16::from(b'k')), "Kelvin 記号は k と別の名前");
        assert_ne!(fold_unit(0x00DF), fold_unit(0x1E9E), "ß と ẞ は別の名前");
    }

    /// 表はサロゲートの単位を写さず、他の単位をサロゲートへ写さない (`fold_code_point` が補助面の文字をそのまま返し、
    /// 基本面の文字を一文字に写すことの前提)。
    #[test]
    fn the_upper_table_keeps_surrogates_apart() {
        for unit in 0..=u16::MAX {
            let surrogate = (0xD800..=0xDFFF).contains(&unit);
            let folded = fold_unit(unit);
            assert_eq!(surrogate, (0xD800..=0xDFFF).contains(&folded), "{unit:04X} -> {folded:04X}");
            if surrogate {
                assert_eq!(folded, unit);
            }
        }
    }

    fn part() -> impl Strategy<Value = String> {
        "[A-Za-z0-9._ \u{e9}\u{c9}\u{3042}]{0,8}"
    }

    fn transfer() -> impl Strategy<Value = Transfer> {
        prop_oneof![
            (any::<u64>(), any::<u32>()).prop_map(|(offset, len)| Transfer::Read { file: FileToken(1), offset, len }),
            (any::<u64>(), prop::collection::vec(any::<u8>(), 0..48)).prop_map(|(offset, data)| Transfer::Write { file: FileToken(1), offset, data: Payload::new(data) }),
            any::<u64>().prop_map(|len| Transfer::Resize { file: FileToken(1), len }),
        ]
    }

    /// 転送の長さ。
    fn length(transfer: &Transfer) -> u64 {
        match transfer {
            Transfer::Read { len, .. } => u64::from(*len),
            Transfer::Write { data, .. } => u64::try_from(data.bytes().len()).unwrap_or(u64::MAX),
            // 長さを変える要求はバイトを運ばない。
            Transfer::Resize { .. } => 0,
        }
    }

    fn offset(transfer: &Transfer) -> u64 {
        match transfer {
            Transfer::Read { offset, .. } | Transfer::Write { offset, .. } => *offset,
            // 長さを変える要求は位置を持たない。
            Transfer::Resize { .. } => 0,
        }
    }

    proptest! {
        /// 名前の全体を写しても、符号点を一つずつ写しても同じ (対になっていないサロゲートと補助面の文字も)。
        #[test]
        fn folding_a_name_folds_each_character(units in prop::collection::vec(prop_oneof![any::<u16>(), 0xD7F0u16..0xE010, 0x41u16..0x7B], 0..12)) {
            let name = Wtf8::from_units(&units);
            let mut folded = Vec::new();
            for code in name.code_points() {
                fold_code_point(code).push_units(&mut folded);
            }
            prop_assert_eq!(folded, fold_name(&name).to_units());
        }

        #[test]
        fn unknown_codes_do_not_come_back(code in any::<u32>()) {
            let known = StorageError::ALL.iter().any(|error| error.code().get() == code);
            prop_assert_eq!(StorageError::from_code(HostError::new(code)).is_some(), known);
        }

        #[test]
        fn a_child_lies_in_its_directory(parts in prop::collection::vec(part(), 0..5), name in part()) {
            let dir = HostPath::new(parts.iter().map(|part| Wtf8::from(part.as_str())).collect());
            let child = dir.child(Wtf8::from(name.as_str()));
            prop_assert_eq!(child.parts().split_last(), Some((&Wtf8::from(name.as_str()), dir.parts())));
            prop_assert_eq!(child.folded().parent(), Some(dir.folded()));
        }

        #[test]
        fn folding_ignores_case_like_windows(parts in prop::collection::vec(part(), 0..5)) {
            let path = HostPath::new(parts.iter().map(|part| Wtf8::from(part.as_str())).collect());
            let folded = path.folded();
            prop_assert_eq!(folded.clone().into_path().folded(), folded.clone(), "冪等");
            prop_assert_eq!(folded.parts().len(), parts.len());
            prop_assert_eq!(folded.parent().map(|parent| parent.parts().to_vec()), folded.parts().split_last().map(|(_, parent)| parent.to_vec()), "直ぐ上");
            let upper = HostPath::new(parts.iter().map(|part| Wtf8::from(part.to_ascii_uppercase())).collect());
            prop_assert_eq!(upper.folded(), folded.clone(), "ASCII の大文字と小文字は同じ");
            let lower = HostPath::new(parts.iter().map(|part| Wtf8::from(part.to_ascii_lowercase())).collect());
            prop_assert_eq!(lower.folded(), folded.clone(), "ASCII の大文字と小文字は同じ");
            prop_assert_eq!(path.parts().iter().map(|part| part.as_str()).collect::<Vec<_>>(), parts.iter().map(|part| Some(part.as_str())).collect::<Vec<_>>());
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

mod payload {
    use proptest::prelude::*;

    proptest! {
        /// 一度の確保で作る長さと `Vec` で受ける長さのどちらも、書いたものを内容とし、断れば断った値を返す。
        #[test]
        fn a_filled_payload_holds_what_was_written(bytes in prop::collection::vec(any::<u8>(), 0..9000)) {
            let filled = sake_host::Payload::filled(bytes.len(), |room| {
                room.copy_from_slice(&bytes);
                Ok::<(), ()>(())
            });
            prop_assert_eq!(filled.map(|payload| payload.bytes().to_vec()), Ok(bytes.clone()));
            prop_assert!(sake_host::Payload::filled(bytes.len(), |_| Err("refused")).is_err_and(|why| why == "refused"));
        }
    }
}
