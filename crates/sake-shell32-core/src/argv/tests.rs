//! コマンド行の分け方とブロックの性質。

use proptest::prelude::*;
use sake_winapi::word::Word;

use super::{block, split};

const QUOTE: u16 = 0x22;
const BACKSLASH: u16 = 0x5C;

/// 分け方に効く字が多く混ざる単位。
fn unit() -> impl Strategy<Value = u16> {
    prop_oneof![Just(u16::from(b'a')), Just(u16::from(b' ')), Just(u16::from(b'\t')), Just(u16::from(b'\n')), Just(QUOTE), Just(BACKSLASH), 1u16..]
}

/// 引用の中で `argument` をそのまま渡す書き方 (`"` の前の `\` は倍にして `\"`、終わりの `\` は倍にする)。
fn quoted(argument: &[u16]) -> Vec<u16> {
    let mut out = vec![QUOTE];
    let mut backslashes = 0usize;
    for &unit in argument {
        if unit == QUOTE {
            out.extend(std::iter::repeat_n(BACKSLASH, backslashes.saturating_add(1)));
        }
        backslashes = if unit == BACKSLASH { backslashes.saturating_add(1) } else { 0 };
        out.push(unit);
    }
    out.extend(std::iter::repeat_n(BACKSLASH, backslashes));
    out.push(QUOTE);
    out
}

/// ブロックの `word` の幅の番地の表と字を読み直す。
fn read_back(base: u32, bytes: &[u8], word: Word) -> Vec<Vec<u16>> {
    let width = usize::try_from(word.size()).unwrap();
    let mut arguments = Vec::new();
    for index in 0usize.. {
        let mut pointer = [0u8; 8];
        let at = index.saturating_mul(width);
        pointer.get_mut(..width).unwrap().copy_from_slice(bytes.get(at..at.saturating_add(width)).unwrap());
        let pointer = u32::try_from(u64::from_le_bytes(pointer)).unwrap();
        if pointer == 0 {
            break;
        }
        let start = usize::try_from(pointer.checked_sub(base).unwrap()).unwrap();
        arguments.push(bytes.get(start..).unwrap().as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).take_while(|unit| *unit != 0).collect());
    }
    arguments
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 引用して並べた引数は、分けると元に戻る。
    #[test]
    fn quoted_arguments_come_back(arguments in prop::collection::vec(prop::collection::vec(unit(), 0..8), 0..6)) {
        let mut line = vec![u16::from(b'p')];
        for argument in &arguments {
            line.push(u16::from(b' '));
            line.extend(quoted(argument));
        }
        let mut expected = vec![vec![u16::from(b'p')]];
        expected.extend(arguments);
        prop_assert_eq!(split(&line), expected);
    }

    /// どの行も一つ以上の引数に分かれ、字の数は行より増えない。
    #[test]
    fn splitting_never_grows(line in prop::collection::vec(unit(), 1..24)) {
        let arguments = split(&line);
        prop_assert!(!arguments.is_empty());
        prop_assert!(arguments.iter().map(Vec::len).sum::<usize>() <= line.len());
    }

    /// ブロックを読み直すと同じ引数になる。
    #[test]
    fn a_block_holds_its_arguments(base in 1u32..0x7000_0000, arguments in prop::collection::vec(prop::collection::vec(1u16.., 0..6), 0..5), wide in any::<bool>()) {
        let word = if wide { Word::Wide } else { Word::Narrow };
        let bytes = block(base, &arguments, word).unwrap();
        prop_assert_eq!(read_back(base, &bytes, word), arguments);
    }
}
