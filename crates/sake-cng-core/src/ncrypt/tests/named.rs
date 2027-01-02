//! 名前の付いた鍵の性質の試験。

use crate::ncrypt::named::NotWalking;
use crate::{Placed, Pointers};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::wide;
use crate::ncrypt::named::{BAD_KEYSET, EXISTS, KeyName, Lookup, Walking, walk_refusal};
use crate::ncrypt::{Creation, Flagged, NcryptKeys, SUCCESS};
use crate::storage::{BAD_FLAGS, INVALID_HANDLE, INVALID_PARAMETER};

/// 置き場の模型の一手。名前は 3 つ、側は利用者か機械。
#[derive(Debug, Clone)]
enum Act {
    Create { name: usize, machine: bool, overwrite: bool },
    Finalize(usize),
    Open { name: usize, machine: bool },
    Delete(usize),
    Free(usize),
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![
        (0usize..3, any::<bool>(), any::<bool>()).prop_map(|(name, machine, overwrite)| Act::Create { name, machine, overwrite }),
        (0usize..6).prop_map(Act::Finalize),
        (0usize..3, any::<bool>()).prop_map(|(name, machine)| Act::Open { name, machine }),
        (0usize..6).prop_map(Act::Delete),
        (0usize..6).prop_map(Act::Free),
    ]
}

/// 名前の付いた鍵のハンドルの模型。
#[derive(Debug, Clone, Copy)]
struct Handle {
    at: u32,
    place: (bool, usize),
    finalized: bool,
    live: bool,
}

/// `side` の一覧を終わりまで読んだ名前。
fn walked(keys: &mut NcryptKeys, side: u32) -> Vec<KeyName> {
    keys.start_walk(Walking { state: 1, flags: side });
    let mut found = Vec::new();
    loop {
        let next = keys.next_name(1);
        let walked = keys.walk(1);
        assert_eq!(next, walked);
        let Ok(Some(one)) = walked else { break };
        found.push(one);
    }
    found
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 名前の付いた鍵の置き場は、側と小文字の名前で引く表と同じ。
    #[test]
    fn named_keys_match_a_model(acts in proptest::collection::vec(act(), 0..14)) {
        let names = [wide("alpha"), wide("Beta"), wide("gamma")];
        let asked = [wide("ALPHA"), wide("beta"), wide("Gamma")];
        let mut keys = NcryptKeys::default();
        let mut handles: Vec<Handle> = Vec::new();
        let mut store: BTreeMap<(bool, usize), ()> = BTreeMap::new();
        for act in acts {
            match act {
                Act::Create { name, machine, overwrite } => {
                    let flags = if machine { 0x20 } else { 0 } | if overwrite { 0x80 } else { 0 };
                    let answer = keys.create(Creation { algorithm: Some(&wide("ECDSA_P256")), name: Some(&names[name]), spec: 0, flags });
                    if !overwrite && store.contains_key(&(machine, name)) {
                        prop_assert_eq!(answer, Some(Err(EXISTS)));
                    } else {
                        let Some(Ok(at)) = answer else { return Err(TestCaseError::fail("create")) };
                        handles.push(Handle { at, place: (machine, name), finalized: false, live: true });
                    }
                }
                Act::Finalize(index) => {
                    let Some(handle) = handles.get_mut(index).filter(|handle| handle.live && !handle.finalized) else { continue };
                    let made = keys.finalize(Flagged { handle: handle.at, flags: 0 }, [9; 32]);
                    prop_assert!(made.is_some());
                    handle.finalized = true;
                    store.insert(handle.place, ());
                }
                Act::Open { name, machine } => {
                    let flags = if machine { 0x20 } else { 0 };
                    let answer = keys.open(Lookup { name: Some(&asked[name]), spec: 0, flags });
                    if store.contains_key(&(machine, name)) {
                        let Some(Ok(at)) = answer else { return Err(TestCaseError::fail("open")) };
                        handles.push(Handle { at, place: (machine, name), finalized: true, live: true });
                    } else {
                        prop_assert_eq!(answer, Some(Err(BAD_KEYSET)));
                    }
                }
                Act::Delete(index) => {
                    let Some(handle) = handles.get_mut(index) else { continue };
                    let answer = keys.delete(Flagged { handle: handle.at, flags: 0 });
                    let expected = if !handle.live {
                        INVALID_HANDLE
                    } else if handle.finalized && store.remove(&handle.place).is_none() {
                        BAD_KEYSET
                    } else {
                        handle.live = false;
                        SUCCESS
                    };
                    prop_assert_eq!(answer, expected);
                }
                Act::Free(index) => {
                    let Some(handle) = handles.get_mut(index) else { continue };
                    prop_assert_eq!(keys.free(handle.at), handle.live);
                    handle.live = false;
                }
            }
            for side in [false, true] {
                let listed = walked(&mut keys, if side { 0x20 } else { 0 });
                let expected: Vec<Vec<u16>> = store.keys().filter(|(machine, _)| *machine == side).map(|&(_, name)| names[name].clone()).collect();
                prop_assert_eq!(listed.iter().map(|one| one.name.clone()).collect::<Vec<_>>(), expected);
            }
        }
        keys.end_walk(1);
        prop_assert_eq!(keys.walk(1), Err(NotWalking));
    }

    /// 一覧は知らない旗と範囲を断る。
    #[test]
    fn a_walk_refuses_other_flags_and_a_scope(flags in any::<u32>(), scoped in any::<bool>()) {
        let known = flags & !0x60 == 0;
        let expected = if !known { Some(BAD_FLAGS) } else if scoped { Some(INVALID_PARAMETER) } else { None };
        prop_assert_eq!(walk_refusal(flags, scoped), expected);
    }

    /// 一覧の一つの並びは、見出しの番地が文字列を指す。
    #[test]
    fn a_key_name_block_points_at_its_strings(name in "[a-z]{0,8}", spec in 0u32..3, base in 0u32..0x7000_0000, wide_pointers in any::<bool>()) {
        let pointers = if wide_pointers { Pointers::Eight } else { Pointers::Four };
        let one = KeyName { name: wide(&name), algorithm: "RSA", spec };
        let Some(block) = one.block(Placed { base, pointers }) else { return Err(TestCaseError::fail("block")) };
        let word = |at: usize| block.get(at..at.saturating_add(4)).and_then(|bytes| bytes.first_chunk::<4>()).map(|bytes| u32::from_le_bytes(*bytes));
        let size = pointers.size();
        prop_assert_eq!(word(size.saturating_mul(2)), Some(spec));
        prop_assert_eq!(word(size.saturating_mul(2).saturating_add(4)), Some(0));
        for (pointer, text) in [(0, name.as_str()), (size, "RSA")] {
            let start = word(pointer).and_then(|at| usize::try_from(at.wrapping_sub(base)).ok());
            let wanted: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
            prop_assert_eq!(start.and_then(|start| block.get(start..start.saturating_add(wanted.len()))), Some(wanted.as_slice()));
        }
    }
}
