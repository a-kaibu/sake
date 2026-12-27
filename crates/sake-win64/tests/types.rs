//! Win32 の型の表と、32 ビットと 64 ビットの間の写し。

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_save::{LoadError, read, write};
    use sake_win64::types::{Count, Direction, Kind, Lost, Pointed, Structure, Value, function, narrow_word, structure, widen_word};

    const TABLE: &str = include_str!("../src/types/win32.tsv");

    /// 表の種類 `kind` の行の欄。
    fn rows(kind: &str) -> Vec<Vec<&'static str>> {
        TABLE.lines().map(|line| line.split('\t').collect::<Vec<_>>()).filter(|columns| columns[0] == kind).collect()
    }

    /// 全ての行を引け、関数の引数の使う構造体は表にある。
    #[test]
    fn every_row_is_read() {
        let functions = rows("fn");
        assert!(functions.len() > 6000);
        for row in functions {
            let found = function(row[1], row[2]).unwrap_or_else(|| panic!("{row:?}"));
            assert_eq!(found.params.len(), row[4].split(',').filter(|code| !code.is_empty()).count(), "{row:?}");
            for value in found.params.iter().chain(&found.answer) {
                let kind = match *value {
                    Value::Pointed(Pointed { to, .. }) => to,
                    Value::Plain(kind) => kind,
                    Value::Word | Value::Single | Value::Double => continue,
                };
                if let Kind::Struct(name) = kind {
                    assert!(rows("struct").iter().any(|row| row[1] == name), "{name}");
                }
            }
        }
        for row in rows("struct") {
            assert_eq!(structure(row[1]).is_none(), row[4] == "?", "{row:?}");
            let Some(found) = structure(row[1]) else { continue };
            // どちらの幅でも、欄は重ならず、構造体の中にある。
            let sizes: Vec<(usize, usize)> = found.fields.iter().map(|field| field.kind.sizes().unwrap()).collect();
            let narrow = found.fields.iter().zip(&sizes).map(|(field, size)| (field.narrow, field.narrow + size.0)).collect();
            let wide = found.fields.iter().zip(&sizes).map(|(field, size)| (field.wide, field.wide + size.1)).collect();
            for (mut ranges, size) in [(narrow, found.narrow), (wide, found.wide)] {
                let ranges: &mut Vec<(usize, usize)> = &mut ranges;
                ranges.sort_unstable();
                assert!(ranges.windows(2).all(|pair| pair[0].1 <= pair[1].0) && ranges.last().is_some_and(|last| last.1 <= size), "{row:?}");
            }
        }
    }

    /// 種類は字句で書き、読む側の表の字句を指す。
    #[test]
    fn every_kind_comes_back_from_a_save() {
        let functions = rows("fn");
        let params = functions.iter().filter_map(|row| function(row[1], row[2])).flat_map(|found| found.params);
        let pointed = params.filter_map(|value| match value {
            Value::Pointed(Pointed { to, .. }) | Value::Plain(to) => Some(to),
            Value::Word | Value::Single | Value::Double => None,
        });
        let fields = rows("struct").iter().filter_map(|row| structure(row[1])).flat_map(|found| found.fields).map(|field| field.kind).collect::<Vec<_>>();
        let kinds: Vec<Kind> = fields.into_iter().chain(pointed).fold(Vec::new(), |mut kinds, kind| {
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
            kinds
        });
        for kind in kinds.iter().copied().chain([Kind::OwnSize, Kind::Same(3)]) {
            assert_eq!(read(&write(&kind)), Ok(kind));
        }
        assert_eq!(read::<Kind>(&write(&"=NO_SUCH_STRUCT".to_owned())), Err(LoadError::Malformed));
    }

    #[test]
    fn known_functions_are_read() {
        let write = function("kernel32", "WriteFile").unwrap();
        let handle = Value::Plain(Kind::Handle);
        let pointer = Value::Plain(Kind::Pointer);
        assert_eq!(write.answer, Some(Value::Word));
        assert_eq!(write.params, [handle, pointer, Value::Word, pointer, Value::Pointed(Pointed { direction: Direction::Both, to: Kind::Struct("OVERLAPPED"), count: Count::One })]);
        let wait = function("kernel32", "WaitForMultipleObjects").unwrap();
        assert_eq!(wait.params[1], Value::Pointed(Pointed { direction: Direction::Read, to: Kind::Handle, count: Count::Param(0) }));
        let groups = function("advapi32", "AdjustTokenGroups").unwrap();
        assert_eq!(groups.params[4], Value::Pointed(Pointed { direction: Direction::Write, to: Kind::Struct("TOKEN_GROUPS"), count: Count::Bytes(3) }));
        assert_eq!(function("kernel32", "ExitProcess").unwrap().answer, None);
        assert_eq!(function("kernel32", "GetLastError").unwrap().params, []);
    }

    #[test]
    fn a_missing_name_is_not_found() {
        for (module, name) in [("kernel32", "NoSuchFunction"), ("", ""), ("zzz", "A"), ("kernel32", "WriteFil"), ("kernel32", "WriteFileX")] {
            assert_eq!(function(module, name), None, "{module}!{name}");
        }
        assert_eq!(structure("NO_SUCH_STRUCT"), None);
        // 欄の数が幅で違う。
        assert_eq!(structure("CONTEXT"), None);
    }

    /// WNDCLASSEXW の全ての欄を、手で組んだ両方の並びと比べる。
    #[test]
    fn a_window_class_changes_width() {
        let class = structure("WNDCLASSEXW").unwrap();
        let words32 = |bytes: &mut Vec<u8>, values: &[u32]| values.iter().for_each(|value| bytes.extend(value.to_le_bytes()));
        let words64 = |bytes: &mut Vec<u8>, values: &[u64]| values.iter().for_each(|value| bytes.extend(value.to_le_bytes()));
        let mut wide = Vec::new();
        words32(&mut wide, &[80, 3]);
        words64(&mut wide, &[0]);
        words32(&mut wide, &[4, 5]);
        words64(&mut wide, &[0x40_0000, 0xFFFF_FFFF_8001_0003, 0x1_0005, 6, 0x7000, 0x8000, 9]);
        let mut narrow = Vec::new();
        words32(&mut narrow, &[48, 3, 0, 4, 5, 0x40_0000, 0x8001_0003, 0x1_0005, 6, 0x7000, 0x8000, 9]);
        assert_eq!(class.to_narrow(&wide), Ok(narrow.clone()));
        let mut back = vec![0; 80];
        assert_eq!(class.to_wide(&narrow, &mut back), Ok(()));
        assert_eq!(back, wide);
        // 他の大きさは変えず、関数に断らせる。
        wide[0] = 72;
        assert_eq!(class.to_narrow(&wide).unwrap()[..4], [72, 0, 0, 0]);
    }

    #[test]
    fn sizes_follow_the_width() {
        for (kind, sizes) in [(Kind::Same(6), (6, 6)), (Kind::OwnSize, (4, 4)), (Kind::Handle, (4, 8)), (Kind::To("p"), (4, 8)), (Kind::Struct("MSG"), (28, 48))] {
            assert_eq!(kind.sizes(), Some(sizes), "{kind:?}");
        }
        assert_eq!(Kind::Struct("NO_SUCH_STRUCT").sizes(), None);
    }

    #[test]
    fn what_does_not_fit_is_named() {
        let high = 0x1_0000_0000;
        for kind in [Kind::Pointer, Kind::Opaque, Kind::Unsigned, Kind::Signed] {
            assert_eq!(narrow_word(kind, high), Err(Lost::Large(high)));
        }
        assert_eq!(narrow_word(Kind::Signed, 0x8000_0000), Err(Lost::Large(0x8000_0000)));
        assert_eq!(narrow_word(Kind::Function, 1), Err(Lost::Function));
        assert_eq!(narrow_word(Kind::Interface, 1), Err(Lost::Interface));
        assert_eq!(narrow_word(Kind::Union, 1), Err(Lost::Union));
        assert_eq!(narrow_word(Kind::To("MSG"), 1), Err(Lost::Nested("MSG")));
        for kind in [Kind::Function, Kind::Interface, Kind::Union, Kind::To("MSG")] {
            assert_eq!(narrow_word(kind, 0), Ok(0));
        }
        let class = structure("WNDCLASSEXW").unwrap();
        assert_eq!(class.to_narrow(&[0; 79]), Err(Lost::Length));
        for len in [79, 81] {
            assert_eq!(class.to_wide(&[0; 48], &mut vec![0; len]), Err(Lost::Length));
        }
        assert_eq!(class.to_wide(&[0; 47], &mut [0; 80]), Err(Lost::Length));
        // 構造体の欄の手続きの番地は、32 ビットに収まれば番地のまま渡し、収まらなければ断る。答えの手続きの番地は広げない。
        let mut wide = [0; 80];
        wide[8] = 0x40;
        assert_eq!(class.to_narrow(&wide).map(|narrow| narrow[8]), Ok(0x40));
        assert_eq!(class.to_narrow(&[1; 80]), Err(Lost::Large(0x0101_0101_0101_0101)));
        assert_eq!(class.to_wide(&[1; 48], &mut [0; 80]), Err(Lost::Function));
    }

    /// 写しても値を失わない構造体。
    fn plain() -> Vec<Structure> {
        rows("struct").iter().filter_map(|row| structure(row[1])).filter(|found| found.fields.iter().all(|field| !matches!(field.kind, Kind::Function | Kind::Interface | Kind::Union | Kind::To(_)))).collect()
    }

    proptest! {
        #[test]
        fn narrowing_and_widening_give_back_the_value(value: u32) {
            for kind in [Kind::Handle, Kind::Pointer, Kind::Opaque, Kind::Signed, Kind::Unsigned] {
                prop_assert_eq!(narrow_word(kind, widen_word(kind, value)), Ok(value));
            }
            prop_assert_eq!(widen_word(Kind::Handle, value).cast_signed(), i64::from(value.cast_signed()));
            prop_assert_eq!(widen_word(Kind::Pointer, value), u64::from(value));
        }

        /// 32 ビットから 64 ビットへ写して戻すと、欄の値は元のまま。
        #[test]
        fn narrowing_and_widening_give_back_the_structure(at: prop::sample::Index, bytes in prop::collection::vec(any::<u8>(), 4096)) {
            let all = plain();
            let found = at.get(&all);
            // 欄の間のすき間だけを 0 にしたもの。
            let mut narrow = vec![0; found.narrow];
            for field in &found.fields {
                let len = field.kind.sizes().unwrap().0;
                narrow[field.narrow..][..len].copy_from_slice(&bytes[field.narrow..][..len]);
            }
            let mut wide = vec![0xA5; found.wide];
            prop_assert_eq!(found.to_wide(&narrow, &mut wide), Ok(()));
            prop_assert_eq!(found.to_narrow(&wide), Ok(narrow));
        }
    }

    proptest! {
        /// ハンドルと構造体は、狭めて広げると元に戻り、構造体の欄の間は変わらない。
        #[test]
        fn values_come_back(handle: i32, words in prop::collection::vec(any::<u32>(), 18)) {
            let wide = i64::from(handle).to_le_bytes();
            let narrow = handle.to_le_bytes().to_vec();
            prop_assert_eq!(Kind::Handle.narrowed(&wide), Ok(narrow.clone()));
            let mut back = [0xCC; 8];
            prop_assert_eq!(Kind::Handle.widened(&narrow, &mut back), Ok(()));
            prop_assert_eq!(back, wide);

            let info = Kind::Struct("STARTUPINFOW");
            let (narrow_len, wide_len) = info.sizes().unwrap();
            let narrow: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).take(narrow_len).collect();
            let mut wide = vec![0xCC; wide_len];
            prop_assert_eq!(info.widened(&narrow, &mut wide), Ok(()));
            prop_assert_eq!(info.narrowed(&wide), Ok(narrow));
            // cb の後ろの 4 バイトのすき間。
            prop_assert_eq!(&wide[4..8], &[0xCC; 4]);
        }
    }

    #[test]
    fn what_cannot_be_converted_is_named() {
        let info = Kind::Struct("STARTUPINFOW");
        let (narrow, wide) = info.sizes().unwrap();
        assert_eq!(info.narrowed(&vec![0xFF; wide]), Err(Lost::Large(u64::MAX)));
        assert_eq!(info.narrowed(&vec![0; wide - 1]), Err(Lost::Length));
        assert_eq!(info.widened(&vec![0; narrow], &mut vec![0; wide - 1]), Err(Lost::Length));
        assert_eq!(info.widened(&vec![0; narrow - 1], &mut vec![0; wide]), Err(Lost::Length));
        assert_eq!(Kind::Function.widened(&[1, 0, 0, 0], &mut [0; 8]), Err(Lost::Function));
        assert_eq!(Kind::Struct("NO_SUCH_STRUCT").narrowed(&[]), Err(Lost::Length));
    }
}
