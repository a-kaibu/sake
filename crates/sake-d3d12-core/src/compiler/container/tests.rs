//! 入れ物を読む性質: 組み立てた入れ物は区画ごとに元の中身が読め、頭の壊れた入れ物は先を読まずに断る。

use proptest::collection::vec;
use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};
use sake_shader::dxbc::assemble;
use sake_winapi::guest::{Guest, Va};

use super::{content, open};
use crate::compiler::INVALID_CALL;

/// 番地 `at` から `bytes` を置いたメモリ。
fn memory(at: u32, bytes: &[u8]) -> sake_ordered::BTreeMap<u32, u8> {
    (at..).zip(bytes.iter().copied()).collect()
}

proptest! {
    #[test]
    fn an_assembled_container_reads_back(parts in vec((any::<[u8; 4]>(), vec(any::<u8>(), 0..40)), 0..5)) {
        let borrowed: Vec<([u8; 4], &[u8])> = parts.iter().map(|(tag, body)| (*tag, body.as_slice())).collect();
        let bytes = assemble(&borrowed).unwrap();
        let mut held = memory(0x1000, &bytes);
        let mut guest = Guest::sole(&mut held);
        let container = open(&mut guest, Va::new(0x1000), u32::try_from(bytes.len()).unwrap()).unwrap().unwrap();
        prop_assert_eq!(container.chunks.len(), parts.len());
        for (chunk, (tag, body)) in container.chunks.clone().into_iter().zip(&parts) {
            prop_assert_eq!(&chunk.tag, tag);
            prop_assert_eq!(&content(&container, &mut guest, chunk).unwrap(), body);
        }
    }

    #[test]
    fn a_broken_head_is_refused_without_reading_further(mut bytes in any::<[u8; 32]>(), size in 32u32..100) {
        if let [magic, ..] = &mut bytes && *magic == b'D' {
            *magic = 0;
        }
        let mut held = memory(0x1000, &bytes);
        let mut guest = Guest::sole(&mut held);
        let made = open(&mut guest, Va::new(0x1000), size);
        prop_assert!(matches!(made, Ok(Err(INVALID_CALL))));
    }
}
