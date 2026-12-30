//! IUnknown の方法の性質。

use kome::Instant;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Operation, Step};

use super::query::{Made, Reply, answer};
use super::release::{Release, add_ref};
use super::{IID_IDIRECTSOUND, IID_IDIRECTSOUNDBUFFER, IID_IDIRECTSOUNDNOTIFY, IID_IUNKNOWN, Lifecycle, kind_of, retain};
use crate::buffer::Buffers;
use crate::object::{Kind, Object, Stage, Version};
use crate::state::Device;

/// 装置。
const DEVICE: u32 = 0x10;
/// その IUnknown の facade。
const FACADE: u32 = 0x20;

fn objects(refs: u32) -> BTreeMap<u32, Object> {
    let device = Device { version: Version::Seven, stage: Stage::Ready, coop_level: 0, coop_hwnd: 0, primary_kept: None };
    let mut objects = BTreeMap::new();
    objects.insert(DEVICE, Object { refs, kind: Kind::Device(device) });
    objects.insert(FACADE, Object { refs: 1, kind: Kind::DeviceUnknown { device: DEVICE, holds: true } });
    objects
}

fn view<'a>(memory: &'a mut BTreeMap<u32, u8>, objects: &'a mut BTreeMap<u32, Object>) -> Buffers<'a> {
    Buffers { guest: Guest::sole(memory), objects, now: Instant::from_nanos(0), cursor_locked: Box::leak(Box::default()) }
}

/// 頼みを全て答えながら Release を回し、戻り値と頼んだことを返す。
fn release(objects: &mut BTreeMap<u32, Object>, this: u32) -> (u32, Vec<Lifecycle>) {
    let mut memory = BTreeMap::new();
    let mut asked = Vec::new();
    let mut step = Release::start(view(&mut memory, objects), (ComObject(this),)).unwrap();
    loop {
        match step {
            Step::Done(answer) => return (answer.value, asked),
            Step::Ask(what, next) => {
                asked.push(what);
                step = Release::resume(view(&mut memory, objects), next, 0).unwrap();
            }
        }
    }
}

proptest! {
    #[test]
    fn prop_references_count_up_and_down(refs in 1_u32..1000, more in 0_u32..5) {
        let mut objects = objects(refs);
        let mut memory = BTreeMap::new();
        for added in 1..=more {
            prop_assert_eq!(add_ref(view(&mut memory, &mut objects), (ComObject(DEVICE),)).unwrap().value, refs.saturating_add(added));
        }
        prop_assert_eq!(retain(&mut objects, DEVICE).unwrap(), refs.saturating_add(more).saturating_add(1));
        prop_assert!(matches!(kind_of(&objects, DEVICE), Ok(Kind::Device(_))));
        prop_assert!(kind_of(&objects, DEVICE + 1).is_err());
        prop_assert_eq!(release(&mut objects, DEVICE).0, refs.saturating_add(more));
    }

    #[test]
    fn prop_the_last_reference_removes_the_object(refs in 1_u32..4) {
        let mut objects = objects(refs);
        // facade が装置の参照を一つ持つので、facade を手放すと装置の参照も減る。
        let (left, asked) = release(&mut objects, FACADE);
        prop_assert_eq!(left, 0);
        prop_assert!(objects.get(&FACADE).is_none());
        prop_assert_eq!(objects.contains_key(&DEVICE), refs > 1);
        prop_assert_eq!(asked.len(), if refs > 1 { 1 } else { 2 });
    }

    #[test]
    fn prop_every_object_answers_its_own_interface(refs in 1_u32..4) {
        let objects = objects(refs);
        prop_assert_eq!(answer(&objects, DEVICE, IID_IDIRECTSOUND).unwrap(), Reply::Existing(DEVICE));
        prop_assert_eq!(answer(&objects, DEVICE, IID_IUNKNOWN).unwrap(), Reply::Made(Made::Device(DEVICE)));
        prop_assert_eq!(answer(&objects, DEVICE, IID_IDIRECTSOUNDNOTIFY).unwrap(), Reply::None);
        prop_assert_eq!(answer(&objects, FACADE, IID_IUNKNOWN).unwrap(), Reply::Existing(FACADE));
        prop_assert_eq!(answer(&objects, FACADE, IID_IDIRECTSOUND).unwrap(), Reply::Existing(DEVICE));
        prop_assert!(answer(&objects, 1, IID_IDIRECTSOUNDBUFFER).is_err());
    }
}
