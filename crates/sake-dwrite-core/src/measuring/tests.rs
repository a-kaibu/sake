use crate::cases::DwriteCase;
use crate::sign::{Signs, get_break_conditions};
use sake_winapi::step::Halt;
use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation as _, Step};

use super::*;
use crate::collections::{self, Model};
use crate::factory::makers::tests::{OUT, memory};
use crate::fallback::{Tongue, WESTERN_FALLBACK};
use crate::fonts::Look;
use crate::format::Choice;
use sake_kernel32_core::codepage::CodePage;
use crate::layout;
use crate::layout::tests::{One, one};
use crate::mapping;

/// レイアウト 1 だけを持つ表。
struct Held(One);

impl collections::Table for Held {
    fn collection(&self, _: ComObject) -> Option<(Model, bool)> {
        None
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

impl mapping::Table for Held {
    fn fallback_factory(&self, _: ComObject) -> Option<u32> {
        None
    }

    fn renewed(&self, _: u32) -> Option<bool> {
        None
    }
}

impl Signs for Held {
    fn sign(&self, _: ComObject) -> Option<&Layout> {
        None
    }
}

impl layout::calls::Table for Held {
    fn layout(&self, this: ComObject) -> Option<&Layout> {
        self.0.layout(this)
    }

    fn layout_mut(&mut self, this: ComObject) -> Option<&mut Layout> {
        self.0.layout_mut(this)
    }

    fn holds_collection(&self, this: ComObject) -> bool {
        self.0.holds_collection(this)
    }
}

fn measurer<'a>(table: &'a mut Held, memory: &'a mut BTreeMap<u32, u8>) -> Measurer<'a> {
    let guest = Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
    Measurer { table, fallbacks: &WESTERN_FALLBACK, user: Tongue::Other, machine: &crate::fonts::WESTERN, files: &[], page: CodePage::Western, guest }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn conflicting_directions_count_nothing(length in 0_usize..8) {
        let mut table = Held(one(length));
        table.0.0.format.choices.set(Choice::Reading, 2);
        let mut memory = memory();
        let step = GetClusterMetrics::start(measurer(&mut table, &mut memory), (ComObject(1), Va::new(0), sake_winapi::args::DataLength(0), Va::new(OUT)));
        prop_assert_eq!(step, Ok(Step::Done(Answer::new(0x8898_500B))));
        prop_assert_eq!(memory.get(&OUT).copied(), Some(0));
    }

    #[test]
    fn a_missing_renderer_is_invalid(context in 0_u32.., x in 0_u32.., y in 0_u32..) {
        let mut table = Held(one(3));
        let mut memory = memory();
        let args = (ComObject(1), Va::new(context), ComObject(0), sake_winapi::args::SingleBits(x), sake_winapi::args::SingleBits(y));
        let step = Draw::start(measurer(&mut table, &mut memory), args);
        prop_assert_eq!(step, Ok(Step::Done(Answer::new(0x8007_0057))));
    }

    #[test]
    fn only_a_sign_has_break_conditions(this in 0_u32..4) {
        let mut table = Held(one(3));
        let mut memory = memory();
        let asked = get_break_conditions(measurer(&mut table, &mut memory), (ComObject(this), Va::new(OUT), Va::new(OUT)));
        prop_assert_eq!(asked, Err(Halt::Refused(DwriteCase::NotObject.into())));
    }
}
