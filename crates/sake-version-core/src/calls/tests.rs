use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_shell32_core::folders::Lookups;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::{Querying, query_value_a, query_value_w};
use crate::VersionCase;
use crate::tree::tests::measured_tree;

const BLOCK: u32 = 0x1000;
const SUB: u32 = 0x3000;
const VALUE: u32 = 0x4000;
const LEN: u32 = 0x4004;
/// 出力の番地の、呼ぶ前のバイト。
const BEFORE: u8 = 0xaa;

fn put(memory: &mut BTreeMap<u32, u8>, at: u32, bytes: &[u8]) {
    memory.extend((at..).zip(bytes.iter().copied()));
}

/// 入れ物 (木、印、A 版の写しの場所)、道筋 `path` (`wide` なら UTF-16)、出力を置いたメモリ。
fn memory(path: &str, wide: bool) -> BTreeMap<u32, u8> {
    let tree = measured_tree();
    let mut memory = BTreeMap::new();
    put(&mut memory, BLOCK, &vec![0; tree.len().saturating_mul(2).saturating_add(4)]);
    put(&mut memory, BLOCK, &tree);
    let mark = u32::try_from(tree.len()).unwrap_or(0);
    put(&mut memory, BLOCK.saturating_add(mark), &crate::SIGNATURE);
    if wide {
        let units: Vec<u8> = path.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        put(&mut memory, SUB, &units);
    } else {
        let bytes: Vec<u8> = path.bytes().chain([0]).collect();
        put(&mut memory, SUB, &bytes);
    }
    put(&mut memory, VALUE, &[BEFORE; 8]);
    memory
}

fn ask(memory: &mut BTreeMap<u32, u8>, lookups: &mut Lookups, wide: bool) -> Result<Answer, Halt> {
    let guest = Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
    let state = Querying { guest, lookups };
    let args = (Va::new(BLOCK), Va::new(SUB), WordOut::narrow(Va::new(VALUE)), Va::new(LEN));
    if wide { query_value_w(state, args) } else { query_value_a(state, args) }
}

fn bytes_at<const N: usize>(memory: &BTreeMap<u32, u8>, at: u32) -> [u8; N] {
    let mut next = at;
    core::array::from_fn(|_| {
        let byte = memory.get(&next).copied();
        next = next.wrapping_add(1);
        match byte {
            Some(byte) => byte,
            None => BEFORE,
        }
    })
}

#[test]
fn a_text_value_is_copied_after_the_tree_only_for_the_ansi_form() {
    let path = "\\StringFileInfo\\041104b0\\FileVersion";
    for wide in [false, true] {
        let mut guest = memory(path, wide);
        let mut lookups = Lookups::default();
        assert_eq!(ask(&mut guest, &mut lookups, wide), Ok(Answer::fail(WinError::SUCCESS, 1)));
        assert_ne!(lookups, Lookups::default());
        assert_eq!(u32::from_le_bytes(bytes_at(&guest, LEN)), 8);
        let value = u32::from_le_bytes(bytes_at(&guest, VALUE));
        if wide {
            assert_eq!(value, BLOCK + 0xb8);
            assert_eq!(&bytes_at::<4>(&guest, value), b"1\0.\0");
        } else {
            assert_eq!(value, BLOCK + 0x138 + 4 + 0xb8);
            assert_eq!(&bytes_at::<8>(&guest, value), b"1.2.3.4\0");
        }
    }
}

#[test]
fn a_block_without_the_mark_is_refused_for_an_ansi_text() {
    let mut guest = memory("\\StringFileInfo\\041104b0\\FileVersion", false);
    put(&mut guest, BLOCK + 0x138, b"XXXX");
    assert_eq!(ask(&mut guest, &mut Lookups::default(), false), Err(Halt::Refused(VersionCase::BufferWithoutFe2x.into())));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn a_missing_name_answers_zero_length_and_leaves_the_value(name in "[a-z]{1,12}", wide in any::<bool>()) {
        let mut guest = memory(&format!("\\Missing{name}"), wide);
        let mut lookups = Lookups::default();
        prop_assert_eq!(ask(&mut guest, &mut lookups, wide), Ok(Answer::fail(WinError::RESOURCE_TYPE_NOT_FOUND, 0)));
        prop_assert_eq!(bytes_at::<4>(&guest, LEN), [0; 4]);
        prop_assert_eq!(bytes_at::<4>(&guest, VALUE), [BEFORE; 4]);
    }

    #[test]
    fn both_forms_name_the_same_binary_value(name in prop::sample::select(vec!["\\", "\\VarFileInfo\\Translation", "\\varfileinfo\\TRANSLATION"])) {
        let mut ansi = memory(name, false);
        let mut wide = memory(name, true);
        prop_assert_eq!(ask(&mut ansi, &mut Lookups::default(), false), ask(&mut wide, &mut Lookups::default(), true));
        prop_assert_eq!(bytes_at::<8>(&ansi, VALUE), bytes_at::<8>(&wide, VALUE));
    }
}
