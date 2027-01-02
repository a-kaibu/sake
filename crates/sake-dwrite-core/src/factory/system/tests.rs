use proptest::prelude::*;

use super::*;
use crate::fonts::Look;
use crate::factory::makers::tests::{OUT, memory, out};
use kome::{InstanceId, ProcessId};
use core::num::NonZeroU32;
use sake_ordered::BTreeMap;

/// 工場は 1、書体の集まりは 2。
#[derive(Default)]
struct Held(Gathered);

impl Table for Held {
    fn gathered(&mut self, ComObject(this): ComObject) -> Option<&mut Gathered> {
        (this == 1).then_some(&mut self.0)
    }
}

impl Collections for Held {
    fn collection(&self, ComObject(this): ComObject) -> Option<(Model, bool)> {
        (this == 2).then_some((Model::Shapes, false))
    }

    fn font(&self, _: ComObject) -> Option<Look> {
        None
    }

    fn face(&self, _: ComObject) -> Option<Look> {
        None
    }

    fn face_type(&self, this: ComObject) -> Option<u32> {
        self.face(this).map(|look| look.row.kind)
    }
}

fn system<'a>(table: &'a mut Held, memory: &'a mut BTreeMap<u32, u8>) -> System<'a> {
    System { table, recheck: Recheck::MissingPath, guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
}

/// 番地 `at` から `text` と終わりの 0 を置く。
fn placed(memory: &mut BTreeMap<u32, u8>, at: u32, text: &str) {
    let bytes = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes);
    for (offset, byte) in (0_u32..).zip(bytes) {
        memory.insert(at.saturating_add(offset), byte);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_collection_is_asked_of_a_factory_only(this in 0_u32..3, check in 0_u32..2) {
        let (mut table, mut memory) = (Held::default(), memory());
        let step = GetSystemFontCollection::start(system(&mut table, &mut memory), (ComObject(this), out(), Bool32(check)));
        prop_assert_eq!(step.is_ok(), this == 1);
        prop_assert_eq!(memory.get(&OUT).copied(), Some(if this == 1 { 0 } else { 0xAA }));
        if let Ok(Step::Ask(Gather::Collection { error, .. }, _)) = step {
            prop_assert_eq!(error, (check != 0).then_some(WinError::SUCCESS));
        }
    }

    #[test]
    fn the_first_check_forgets_the_shared_collections(collection in 3_u32..100, silent in any::<bool>()) {
        let recheck = if silent { Recheck::Silent } else { Recheck::MissingPath };
        let mut gathered = Gathered::default();
        gathered.keep(Asked::USUAL, collection);
        prop_assert_eq!(gathered.known(Asked::USUAL), Some(collection));
        prop_assert_eq!(gathered.check(recheck), Some(WinError::SUCCESS));
        prop_assert!(gathered.renewed());
        prop_assert_eq!(gathered.known(Asked::USUAL), None);
        gathered.keep(Asked::USUAL, collection);
        prop_assert_eq!(gathered.check(recheck), (!silent).then_some(WinError::PATH_NOT_FOUND));
        prop_assert_eq!(gathered.known(Asked::USUAL), Some(collection));
        gathered.forget(collection);
        prop_assert_eq!(gathered.known(Asked::USUAL), None);
    }

    #[test]
    fn a_format_takes_a_tagged_locale(locale in "[a-zA-Z]{2}-[a-zA-Z]{2}|[0-9 ]{1,4}", weight in prop_oneof![Just(400), Just(0)]) {
        let (mut table, mut memory) = (Held::default(), memory());
        placed(&mut memory, 0x3000, "Meiryo");
        placed(&mut memory, 0x4000, &locale);
        let args = (ComObject(1), Va::new(0x3000), ComObject(0), EnumNumber(weight), EnumNumber(0), EnumNumber(5), SingleBits(12.0_f32.to_bits()), Va::new(0x4000), out());
        let step = CreateTextFormat::start(system(&mut table, &mut memory), args).unwrap();
        let units: Vec<u16> = locale.encode_utf16().collect();
        match step {
            Step::Done(answer) => prop_assert!(weight == 0 && answer.value == E_INVALIDARG),
            Step::Ask(Gather::Prepared, _) => prop_assert!(!tagged(&units)),
            Step::Ask(Gather::Format { locale: kept, .. }, _) => {
                let lowered: Vec<u16> = locale.to_ascii_lowercase().encode_utf16().collect();
                prop_assert_eq!(kept, lowered);
            }
            Step::Ask(Gather::Collection { .. }, _) => prop_assert!(false),
        }
    }
}
