use sake_winapi::word::Word;
use proptest::prelude::*;

use super::*;

fn widths() -> impl Strategy<Value = Word> {
    prop_oneof![Just(Word::Narrow), Just(Word::Wide)]
}

fn names() -> impl Strategy<Value = Vec<String>> {
    prop::collection::vec("[a-zA-Z あ]{0,12}", 1..5)
}

fn table(names: &[String]) -> [Field; 2] {
    let rows = names.iter().flat_map(|name| [Field::Text(Some(name.clone())), Field::Sid(vec![1, 0, 0, 0, 0, 0, 0, 5])]).collect();
    [Field::Word(u32::try_from(names.len()).unwrap()), Field::Array(rows)]
}

fn word(block: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(*block[at..].first_chunk().unwrap())
}

proptest! {
    #[test]
    fn the_size_does_not_depend_on_the_place(names in names(), base in 0_u32..0x7000_0000, width in widths()) {
        let table = table(&names);
        prop_assert_eq!(encode(&table, base, width).unwrap().len(), encode(&table, 0, width).unwrap().len());
    }

    #[test]
    fn texts_read_back_through_their_pointers(names in names(), base in 0x1000_u32..0x7000_0000, width in widths()) {
        let block = encode(&table(&names), base, width).unwrap();
        let step = if width == Word::Narrow { 4 } else { 8 };
        let at = |pointer: u32| usize::try_from(pointer.checked_sub(base).unwrap()).unwrap();
        // 見出しは数と行の番地。行は文字列の構造体と SID の番地。
        let rows = at(word(&block, step));
        for (index, name) in names.iter().enumerate() {
            let row = rows.wrapping_add(index.wrapping_mul(step).wrapping_mul(3));
            let length = usize::from(u16::from_le_bytes(*block[row..].first_chunk().unwrap()));
            let text = at(word(&block, row.wrapping_add(step)));
            let expected: Vec<u8> = name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
            prop_assert_eq!(&block[text..][..length.wrapping_add(2)], expected.as_slice());
            prop_assert_eq!(block[at(word(&block, row.wrapping_add(step.wrapping_mul(2))))], 1);
        }
    }
}
