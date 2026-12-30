//! 状態の物の方法の性質の試験。

use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::super::testing::{OUT, ROOM, THIS, a_device, contexts, memory, table, words};
use crate::lives::Id;
use crate::object::binding::Sealing;
use crate::object::lookup;
use super::*;

fn state<'a>(objects: &'a mut Objects<Kind>, memory: &'a mut BTreeMap<u32, u8>) -> Swapping<'a> {
    Swapping { objects, guest: Guest::sole(memory) }
}

/// 直ちの文脈の面。
const CONTEXT: u32 = 0x0003_0000;
/// 入れる状態の物の面。
const OTHER: u32 = 0x0004_0000;
/// 前の状態の物の面。
const OLD: u32 = 0x0005_0000;

/// ID3D11Device の IID。
const DEVICE: [u8; 16] = [0xdb, 0x6d, 0x6f, 0xdb, 0x77, 0xac, 0x88, 0x4e, 0x82, 0x53, 0x81, 0x9d, 0xf9, 0xbb, 0xf1, 0x40];

proptest! {
    #[test]
    fn a_state_is_made_only_for_a_listed_level(sdk in 0u32..10) {
        let mut objects = table(a_device());
        let mut bytes = memory(0);
        bytes.extend((ROOM..).zip([0x00, 0xB0, 0, 0]));
        let iid_at = ROOM.saturating_add(8);
        bytes.extend((iid_at..).zip(DEVICE));
        let args = (ComObject(THIS), Flags(0), Va::new(ROOM), Number(1), Number(sdk), Va::new(iid_at), Va::new(0), Va::new(OUT));
        let step = CreateDeviceContextState::start(state(&mut objects, &mut bytes), args);
        let made = matches!(step, Ok(Step::Ask(..)));
        prop_assert_eq!(made, sdk == crate::context_state::SDK_VERSION);
        if !made {
            prop_assert_eq!(words(&bytes), vec![0]);
        }
    }

    #[test]
    fn swapping_twice_returns_the_first_state(address in any::<u32>()) {
        let (mut objects, first, _) = contexts(None);
        let device = objects.id(THIS).expect("装置");
        objects.show(first, Face::Main, CONTEXT).expect("文脈の面");
        let made = Stored { level: 0xB000, pipeline: Pipeline::default(), ten: false };
        let other = objects.place(Kind::Child(Child::ContextState(Box::new(made))), vec![device], Vec::new()).expect("状態の物");
        objects.retain(other).expect("参照");
        objects.show(other, Face::Main, OTHER).expect("状態の物の面");
        let mut bytes = memory(0);
        let old = swap(&mut objects, &mut bytes, OTHER, address)?;
        prop_assert_eq!(current(&objects, first), Some(other));
        prop_assert_eq!(words(&bytes), vec![address]);
        objects.show(old, Face::Main, OLD).expect("前の状態の面");
        prop_assert_eq!(swap(&mut objects, &mut bytes, OLD, address)?, other);
        prop_assert_eq!(current(&objects, first), Some(old));
    }
}

/// 文脈の今の状態の番号。
fn current(objects: &Objects<Kind>, context: Id) -> Option<Id> {
    lookup::pipeline(objects, context).ok().and_then(|pipeline| pipeline.state)
}

/// 面 `next` の状態を入れて、前の状態の物を返す。
fn swap(objects: &mut Objects<Kind>, bytes: &mut BTreeMap<u32, u8>, next: u32, address: u32) -> Result<Id, TestCaseError> {
    let args = (ComObject(CONTEXT), ComObject(next), Va::new(OUT));
    let step = SwapDeviceContextState::start(state(objects, bytes), args);
    let Ok(Step::Ask(Sealing::Show(Making { which: Which::Known(old), .. }), shown)) = step else { return Err(TestCaseError::fail("前の状態を見せない")) };
    let step = SwapDeviceContextState::resume(state(objects, bytes), shown, address);
    let Ok(Step::Ask(Sealing::Drop(_), _)) = step else { return Err(TestCaseError::fail("前の状態を手放さない")) };
    Ok(old)
}
