use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::object::Face;

const TURNER: u32 = 0x100;
/// ゲストの源。物の番地に表があり、表の番号ごとの呼び先は 0x9000 から。
const SOURCE: u32 = 0x1000;
const TABLE: u32 = 0x2000;
const TARGETS: u32 = 0x9000;

fn memory() -> BTreeMap<u32, u8> {
    let object = (SOURCE..).zip(TABLE.to_le_bytes());
    let table = (0_u32..8).flat_map(|slot| (TABLE.saturating_add(slot.saturating_mul(4))..).zip(TARGETS.saturating_add(slot).to_le_bytes()));
    object.chain(table).collect()
}

fn table() -> Objects {
    let mut objects = Objects::default();
    objects.insert(Face::Turner, TURNER, Object::Turner(Turning::New));
    objects
}

fn lent<'a>(objects: &'a mut Objects, listed: &'a mut Listed, memory: &'a mut BTreeMap<u32, u8>) -> State<'a> {
    let guest = Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
    State { objects, listed, guest }
}

/// 呼んだ源の答え。`blocks` は渡した場所の中身。
fn returned(value: u32, blocks: &[&[u8]]) -> Returned {
    Returned { value, blocks: blocks.iter().map(|block| block.to_vec()).collect() }
}

proptest! {
    #[test]
    fn a_guest_source_is_asked_until_it_is_held(width in 1_u32..100, height in 1_u32..100, options in 0_u32..4) {
        let (mut objects, mut listed, mut memory) = (table(), Listed::default(), memory());
        let args = (ComObject(TURNER), ComObject(SOURCE), EnumNumber(options));
        let mut step = InitializeFlipRotator::start(lent(&mut objects, &mut listed, &mut memory), args);
        let size = [width.to_le_bytes(), height.to_le_bytes()];
        let mut calls = Vec::new();
        while let Ok(Step::Ask(invoke, next)) = step {
            let slot = invoke.target.wrapping_sub(TARGETS);
            calls.push(slot);
            let answer = match slot {
                QUERY_INTERFACE => returned(E_NOINTERFACE, &[&[], &[0; 4]]),
                GET_PIXEL_FORMAT => returned(0, &[&guid(0x6FDD_C324_4E03_4BFE_B185_3D77_768D_C90F)]),
                GET_SIZE => returned(0, &[&size[0], &size[1]]),
                _ => returned(1, &[]),
            };
            step = InitializeFlipRotator::resume(lent(&mut objects, &mut listed, &mut memory), next, answer);
        }
        let done = matches!(step, Ok(Step::Done(Answer { value: 0, .. })));
        prop_assert!(done);
        let turned = matches!(objects.kind_ref(TURNER), Some(Object::GuestTurner(outside)) if outside.source == SOURCE);
        prop_assert!(turned);
        prop_assert_eq!(calls.last().copied(), Some(ADD_REF));
    }

    #[test]
    fn a_missing_source_is_an_invalid_argument(options in 0_u32..8) {
        let (mut objects, mut listed, mut memory) = (table(), Listed::default(), memory());
        let args = (ComObject(TURNER), ComObject(0), EnumNumber(options));
        let step = InitializeFlipRotator::start(lent(&mut objects, &mut listed, &mut memory), args);
        let invalid = matches!(step, Ok(Step::Done(Answer { value: 0x8007_0057, .. })));
        prop_assert!(invalid);
    }
}
