//! シェーダーのコードを読む関数の性質。

use proptest::collection::vec;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Fourcc;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::*;
use crate::shader::CONSTANT_TABLE;

/// コードを置く番地。
const CODE: u32 = 0x1000;
/// 出力先の番地。
const OUT: u32 = 0x2000;
/// 2.0 の画素シェーダーの版。
const PS20: u32 = 0xFFFF_0200;
/// 終わりの語。
const END: u32 = 0x0000_FFFF;

fn memory(code: &[u32]) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (OUT..OUT.saturating_add(0x100)).map(|at| (at, 0xAA)).collect();
    memory.extend((CODE..).zip(code.iter().flat_map(|word| word.to_le_bytes())));
    memory
}

/// 本体が `body` の注釈一つを持つコード。
fn commented(mark: u32, body: &[u32]) -> Vec<u32> {
    let length = u32::try_from(body.len().saturating_add(1)).expect("収まる");
    let mut code = vec![PS20, 0xFFFE | length << 16, mark];
    code.extend_from_slice(body);
    code.push(END);
    code
}

fn word(memory: &mut BTreeMap<u32, u8>, at: u32) -> u32 {
    let [word] = Guest::sole(memory).words(Va::new(at)).expect("読める番地");
    word
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn shader_code_is_read_to_its_end(body in vec(0u32..0x1000, 0..8), mark in any::<u32>()) {
        let code = commented(mark, &body);
        let mut memory = memory(&code);
        let bytes = u32::try_from(code.len()).expect("収まる").saturating_mul(4);
        prop_assert_eq!(shader_size(Guest::sole(&mut memory), (Va::new(CODE),)), Ok(Answer::new(bytes)));
        prop_assert_eq!(shader_size(Guest::sole(&mut memory), (Va::new(0),)), Ok(Answer::new(0)));
        prop_assert_eq!(shader_version(Guest::sole(&mut memory), (Va::new(CODE),)), Ok(Answer::new(PS20)));
        prop_assert_eq!(shader_version(Guest::sole(&mut memory), (Va::new(0),)), Ok(Answer::new(0)));
        prop_assert!(shader_size(Guest::sole(&mut memory), (Va::new(0x9000),)).is_err());
    }

    #[test]
    fn a_comment_is_found_by_its_mark(body in vec(0u32..0x1000, 1..8), mark in any::<u32>()) {
        let mut memory = memory(&commented(mark, &body));
        let outputs = (Va::new(OUT), Va::new(OUT.saturating_add(4)));
        let found = find_shader_comment(Guest::sole(&mut memory), (Va::new(CODE), Fourcc(mark), outputs.0, outputs.1));
        prop_assert_eq!(found, Ok(Answer::new(0)));
        prop_assert_eq!(word(&mut memory, OUT), CODE.saturating_add(12));
        prop_assert_eq!(word(&mut memory, OUT.saturating_add(4)), u32::try_from(body.len()).expect("収まる").saturating_mul(4));
        let missing = find_shader_comment(Guest::sole(&mut memory), (Va::new(CODE), Fourcc(mark ^ 1), outputs.0, Va::new(0)));
        prop_assert_eq!(missing, Ok(Answer::new(1)));
        prop_assert_eq!(word(&mut memory, OUT), 0);
        let none = find_shader_comment(Guest::sole(&mut memory), (Va::new(0), Fourcc(mark), outputs.0, outputs.1));
        prop_assert_eq!(none, Ok(Answer::new(0x8876_086C)));
    }

    #[test]
    fn declarations_are_listed_by_side(sets in vec(0u32..4, 0..5)) {
        let count = u32::try_from(sets.len()).expect("収まる");
        let mut table = vec![28, 0, 0, count, 28, 0, 0];
        for (name, set) in (0u32..).zip(&sets) {
            table.extend([name, *set, 0, 0, 0]);
        }
        let code = commented(CONSTANT_TABLE, &table);
        let mut memory = memory(&code);
        let samplers = u32::try_from(sets.iter().filter(|set| **set == 3).count()).expect("収まる");
        let (names, total) = (Va::new(OUT), Va::new(OUT.saturating_add(0x40)));
        prop_assert_eq!(shader_samplers(Guest::sole(&mut memory), (Va::new(CODE), names, total)), Ok(Answer::new(0)));
        prop_assert_eq!(word(&mut memory, total.get()), samplers);
        for side in [shader_input_semantics, shader_output_semantics] {
            prop_assert_eq!(side(Guest::sole(&mut memory), (Va::new(CODE), names, total)), Ok(Answer::new(0)));
            prop_assert_eq!(word(&mut memory, total.get()), 0);
            prop_assert_eq!(side(Guest::sole(&mut memory), (Va::new(0), names, total)), Ok(Answer::new(0x8876_086C)));
        }
    }
}
