//! ゲストのメモリの長い読み出しを、番地を一つずつ読んだものと比べる。

use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::{Access, CHUNK_LEN, Guest, Va};
use crate::step::{Answer, Halt};

/// 番地の下の桁を中身にしたバイト。
const fn content(at: u32) -> u8 {
    at.to_le_bytes()[0] ^ at.to_le_bytes()[2]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// 一度に読む大きさをまたいでも、続いた番地のバイトを読み、無い番地があれば始めの所で止まる。
    #[test]
    fn a_long_read_is_the_bytes_in_order(chunks in 0_u32..3, around in 0_u32..5, base in 0_u32..9, hole in prop::option::of(0_u32..3 * CHUNK_LEN)) {
        let len = chunks.saturating_mul(CHUNK_LEN).saturating_add(around);
        let end = base.saturating_add(len);
        let gap = hole.map(|at| base.saturating_add(at)).filter(|at| *at < end);
        let mut memory: BTreeMap<u32, u8> = BTreeMap::new();
        for at in (base..end).filter(|at| Some(*at) != gap) {
            memory.insert(at, content(at));
        }
        let mut guest = Guest::sole(&mut memory);
        let read = guest.read_vec(Va::new(base), usize::try_from(len).map_err(|_| TestCaseError::fail("長さ"))?);
        match (read, gap) {
            (Ok(bytes), None) => prop_assert_eq!(bytes, (base..end).map(content).collect::<Vec<u8>>()),
            (Err(Halt::Fault(fault)), Some(gap)) => prop_assert!(fault.addr == gap && fault.access == Access::Read),
            (other, gap) => prop_assert!(false, "{:?} {:?}", other, gap),
        }
    }

    /// 読める確かめは、全ての番地が在るときだけ成り立つ。
    #[test]
    fn a_range_is_readable_only_when_every_byte_is(len in 0_u32..3 * CHUNK_LEN, hole in prop::option::of(0_u32..3 * CHUNK_LEN)) {
        let gap = hole.filter(|at| *at < len);
        let mut memory: BTreeMap<u32, u8> = (0..len).filter(|at| Some(*at) != gap).map(|at| (at, 0)).collect();
        let asked = usize::try_from(len).map_err(|_| TestCaseError::fail("長さ"))?;
        let found = Guest::sole(&mut memory).readable(Va::new(0), asked);
        match (found, gap) {
            (Ok(()), None) => {}
            (Err(Halt::Fault(fault)), Some(gap)) => prop_assert!(fault.addr == gap),
            (other, gap) => prop_assert!(false, "{:?} {:?}", other, gap),
        }
    }

    /// 語は小さい桁から並び、NULL の任意の出力先には何も書かない。
    #[test]
    fn words_are_written_low_byte_first(words in prop::collection::vec(any::<u32>(), 0..6)) {
        let len = u32::try_from(words.len()).map_err(|_| TestCaseError::fail("長さ"))?.saturating_mul(4);
        let mut memory: BTreeMap<u32, u8> = (8..8_u32.saturating_add(len)).map(|at| (at, 0)).collect();
        let mut guest = Guest::sole(&mut memory);
        prop_assert_eq!(guest.write_optional_words(Va::new(0), &words), Ok(()));
        prop_assert_eq!(guest.answer_words(Va::new(8), &words), Ok(Answer::new(0)));
        prop_assert_eq!(guest.write_words(Va::new(8), &words), Ok(()));
        prop_assert_eq!(guest.write_optional_words(Va::new(8), &words), Ok(()));
        let written: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        prop_assert_eq!(memory.into_values().collect::<Vec<u8>>(), written);
    }

    /// 短い列の読み出しは、置き場に収まる長さでも超える長さでも、長い読み出しと同じ列を返す。
    #[test]
    fn short_reads_agree_with_the_long_ones(text in prop::collection::vec(1_u8..=255, 0..300)) {
        let mut memory: BTreeMap<u32, u8> = text.iter().copied().chain([0, 0]).zip(0_u32..).map(|(byte, at)| (at, byte)).collect();
        let mut guest = Guest::sole(&mut memory);
        let counted = guest.short_vec(Va::new(0), text.len()).map(|bytes| bytes.to_vec());
        prop_assert_eq!(counted, guest.read_vec(Va::new(0), text.len()));
        let ended = guest.short_string(Va::new(0)).map(|bytes| bytes.map(|bytes| bytes.to_vec()));
        prop_assert_eq!(ended, guest.c_string(Va::new(0), usize::MAX));
        let wide = guest.short_wide_string(Va::new(0)).map(|units| units.map(|units| units.to_vec()));
        prop_assert_eq!(wide, guest.wide_string(Va::new(0), usize::MAX));
    }
}
