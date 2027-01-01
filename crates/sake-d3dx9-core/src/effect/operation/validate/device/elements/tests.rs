use super::{inputs, probe};

fn code(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// `dcl_usage` と入力レジスタ `register` の 3 語。
fn declared(usage: u32, index: u32, register: u32) -> [u32; 3] {
    [0x0200_001F, 0x8000_0000 | usage | (index << 16), 0x900F_0000 | register]
}

#[test]
fn the_kept_declaration_is_a_position_and_eight_texture_coordinates() {
    let bytes = probe();
    assert_eq!(bytes.len(), 10 * 8);
    assert_eq!(bytes[8..16], [0, 0, 12, 0, 3, 0, 5, 0]);
    assert_eq!(bytes[64..72], [0, 0, 124, 0, 3, 0, 5, 7]);
}

#[test]
fn elements_follow_the_declarations_not_the_registers() {
    let mut words = vec![0xFFFE_0200];
    words.extend(declared(3, 0, 3));
    words.extend(declared(0, 0, 0));
    words.push(0x0000_FFFF);
    let wanted = [[0_u8, 0, 0, 0, 2, 0, 3, 0], [0, 0, 12, 0, 2, 0, 0, 0], [0xFF, 0, 0, 0, 17, 0, 0, 0]].concat();
    assert_eq!(inputs(&code(&words)), Some(wanted));
    assert_eq!(inputs(&code(&[0xFFFE_0200, 0x0000_FFFF])), None);
}

proptest::proptest! {
    #[test]
    fn any_code_is_read(words in proptest::collection::vec(proptest::num::u32::ANY, 0..40)) {
        let found = inputs(&code(&words));
        proptest::prop_assert!(found.is_none_or(|bytes| bytes.len() % 8 == 0));
    }
}
