use super::{CODE_END, DECLARATION_END, Fault, VERTEX_CONSTANTS, check_pixel_code, code_tail, declaration_tail, parse_declaration, parse_vertex_code};
use crate::common::shader::input::Format;
use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};

/// D3DVSD_STREAM(`stream`)。
const fn stream(stream: u32) -> u32 {
    1 << 29 | stream
}

/// D3DVSD_REG(`register`, `kind`)。
const fn register(register: u32, kind: u32) -> u32 {
    2 << 29 | kind << 16 | register
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn token_tails_follow_the_bit_fields(token in any::<u32>()) {
        let constants = if token >> 29 == 4 { (token >> 25 & 15).wrapping_mul(4) } else { 0 };
        prop_assert_eq!(declaration_tail(token), constants);
        let code = match (token >> 31, token & 0xFFFF) {
            (0, 0xFFFE) => token >> 16,
            (0, 81) => 5,
            _ => 0,
        };
        prop_assert_eq!(code_tail(token), code);
    }

    /// 流れ 0 に一つずつ足した入力は、足した順に隙間なく並ぶ。
    #[test]
    fn a_declaration_reads_back_what_was_written(kinds in vec(0u32..6, 1..16)) {
        let mut words = vec![stream(0)];
        words.extend((0..).zip(&kinds).map(|(at, kind)| register(at, *kind)));
        words.push(DECLARATION_END);
        let declared = parse_declaration(&words);
        prop_assert!(declared.is_ok());
        if let Ok(declared) = declared {
            let mut offset = 0;
            for ((at, element), kind) in (0..).zip(&declared.elements).zip(&kinds) {
                let format = Format::of(*kind);
                prop_assert_eq!(Some(element.format), format);
                prop_assert_eq!((element.stream, element.register, element.offset), (0, at, offset));
                offset = element.format.size().wrapping_add(offset);
            }
            prop_assert_eq!(declared.elements.len(), kinds.len());
            prop_assert_eq!(declared.inputs, !0u32 >> (32_usize.wrapping_sub(kinds.len())));
        }
        // 流れを選ぶ前の入力と、終わりの語の無い宣言は拒む。
        prop_assert_eq!(parse_declaration(&words[1..]), Err(Fault::Invalid));
        prop_assert_eq!(parse_declaration(&words[..words.len().wrapping_sub(1)]), Err(Fault::Invalid));
    }

    #[test]
    fn declared_constants_are_kept(at in 0u32..VERTEX_CONSTANTS, value in any::<[u32; 4]>()) {
        let mut words = vec![stream(0), register(0, 2), 4 << 29 | 1 << 25 | at];
        words.extend(value);
        words.push(DECLARATION_END);
        prop_assert_eq!(parse_declaration(&words).map(|declared| declared.constants), Ok(vec![(at, value)]));
    }

    /// `mov oPos, v{input}` は、その入力が宣言にある時だけ通る。
    #[test]
    fn vertex_code_needs_its_inputs_declared(input in 0u32..16, inputs in any::<u16>()) {
        let words = [0xFFFE_0101, 1, 0xC00F_0000, 0x90E4_0000 | input, CODE_END];
        let parsed = parse_vertex_code(&words, u32::from(inputs));
        prop_assert_eq!(parsed.is_ok(), u32::from(inputs) >> input & 1 == 1);
    }

    #[test]
    fn pixel_code_is_refused_by_version(version in any::<u32>()) {
        let checked = check_pixel_code(&[version, CODE_END]);
        prop_assert_eq!(checked.is_ok(), (0xFFFF_0100..=0xFFFF_0104).contains(&version));
    }
}
