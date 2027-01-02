//! x64 の関数の表を、頭から見つけて二分探索で引く。

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_pe::exception_table;
    use sake_win64::unwind::Function;

    /// 例外のディレクトリが `directory` の、大きさ `size` の PE32+ のイメージの頭。
    fn header(size: u32, directory: (u32, u32)) -> Vec<u8> {
        const PE: usize = 0x80;
        const OPTIONAL: usize = PE.checked_add(24).unwrap();
        let mut out = vec![0u8; 0x400];
        let mut put = |at: usize, bytes: &[u8]| out.get_mut(at..).and_then(|rest| rest.get_mut(..bytes.len())).unwrap().copy_from_slice(bytes);
        put(0, b"MZ");
        put(0x3C, &u32::try_from(PE).unwrap().to_le_bytes());
        put(PE, b"PE\0\0");
        put(PE.saturating_add(20), &240u16.to_le_bytes());
        put(OPTIONAL, &0x20Bu16.to_le_bytes());
        put(OPTIONAL.saturating_add(56), &size.to_le_bytes());
        put(OPTIONAL.saturating_add(108), &16u32.to_le_bytes());
        put(OPTIONAL.saturating_add(136), &directory.0.to_le_bytes());
        put(OPTIONAL.saturating_add(140), &directory.1.to_le_bytes());
        out
    }

    #[test]
    fn the_header_of_an_image_names_its_table() {
        let table = exception_table(&header(0x5000, (0x3000, 36))).unwrap();
        assert_eq!((table.count(), table.entry(0), table.entry(2), table.entry(3)), (3, Some(0x3000), Some(0x3018), None));
        for (directory, count) in [((0, 0), Some(0)), ((0x3000, 0), Some(0)), ((0x4FF8, 12), None)] {
            assert_eq!(exception_table(&header(0x5000, directory)).map(sake_pe::Functions::count), count, "{directory:?}");
        }
        let mut narrow = header(0x5000, (0x3000, 36));
        narrow[0x98..0x9A].copy_from_slice(&0x10Bu16.to_le_bytes());
        for damaged in [&narrow[..], &header(0x5000, (0x3000, 36))[..0x90], &[0u8; 0x400]] {
            assert!(exception_table(damaged).is_none());
        }
    }

    /// 始まりの順に並んだ、重ならない関数。
    fn functions() -> impl Strategy<Value = Vec<Function>> {
        prop::collection::vec((0u32..64, 1u32..64), 0..40).prop_map(|spans| {
            let mut at = 0u32;
            spans
                .into_iter()
                .map(|(gap, len)| {
                    let start = at.checked_add(gap).unwrap();
                    at = start.checked_add(len).unwrap();
                    Function { start, end: at, unwind: start ^ 0x55 }
                })
                .collect()
        })
    }

    proptest! {
        #[test]
        fn searched_like_the_table_in_memory(functions in functions(), rva in 0u32..6000) {
            let count = u32::try_from(functions.len()).unwrap();
            let table = exception_table(&header(0x5000, (0x3000, count.checked_mul(Function::BYTES).unwrap()))).unwrap();
            let expected = (0u32..).zip(functions.iter().copied()).find(|(_, function)| (function.start..function.end).contains(&rva));
            let found = table.search(rva, |index| Ok::<_, ()>(table.entry(index).and_then(|_| functions.get(usize::try_from(index).unwrap()).copied())));
            prop_assert_eq!(found, Ok(expected));
            prop_assert_eq!(table.search(rva, |_| Err::<Option<Function>, _>(7)), if count == 0 { Ok(None) } else { Err(7) });
        }
    }
}
