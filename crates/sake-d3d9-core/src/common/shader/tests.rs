//! 命令の並びを切り分ける性質。組み立てた語の列を読み戻す。

use super::{DEF, Fault, instructions};
use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, Strategy, any, prop_assert_eq, prop_oneof, proptest};

/// 語の列の一片: 引数の付く命令、定数を置く命令、注釈。
#[derive(Clone, Debug)]
enum Piece {
    Instruction(u32, Vec<u32>),
    Comment(Vec<u32>),
}

impl Piece {
    /// 一片の語を `words` に足す。
    fn write(&self, words: &mut Vec<u32>) {
        match self {
            Piece::Instruction(token, operands) => {
                words.push(*token);
                words.extend_from_slice(operands);
            }
            Piece::Comment(body) => {
                let length = u32::try_from(body.len()).unwrap_or(0);
                words.push(length.wrapping_shl(16) | 0xFFFE);
                words.extend_from_slice(body);
            }
        }
    }
}

/// 一片。命令の語と引数の語は、上の桁の印で分かれる。
fn pieces() -> impl Strategy<Value = Piece> {
    let operand = || any::<u32>().prop_map(|word| word | 0x8000_0000);
    prop_oneof![
        ((0..80u32), vec(operand(), 0..5)).prop_map(|(token, operands)| Piece::Instruction(token, operands)),
        vec(any::<u32>(), 5).prop_map(|operands| Piece::Instruction(DEF, operands)),
        vec(any::<u32>(), 0..5).prop_map(Piece::Comment),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn instructions_read_back_without_comments((pieces, rest) in (vec(pieces(), 0..8), vec(any::<u32>(), 0..4))) {
        let mut words = Vec::new();
        for piece in &pieces {
            piece.write(&mut words);
        }
        let expected: Vec<(u32, &[u32])> = pieces.iter().filter_map(|piece| match piece {
            Piece::Instruction(token, operands) => Some((*token, operands.as_slice())),
            Piece::Comment(_) => None,
        }).collect();
        prop_assert_eq!(instructions(&words), Err(Fault::Invalid));
        words.push(0x0000_FFFF);
        words.extend(rest);
        prop_assert_eq!(instructions(&words), Ok(expected));
    }
}
