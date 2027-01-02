use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;

use super::*;
use crate::factory::makers::tests::{NAME, OUT, memory, out};
use crate::fonts::Look;
use crate::locales::names::Found;
use crate::collections::Model;

/// 工場は 1。書体の実体は無い。
struct Held;

impl makers::Table for Held {
    fn is_factory(&self, ComObject(this): ComObject) -> bool {
        this == 1
    }

    fn find_name(&mut self, _: &[u16]) -> Found {
        Found::Unknown
    }
}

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

impl Table for Held {}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_run_needs_a_factory_and_a_face(this in 0_u32..3, face in any::<u32>()) {
        let mut memory = memory();
        for (offset, byte) in (0_u32..).zip(face.to_le_bytes()) {
            memory.insert(NAME.saturating_add(offset), byte);
        }
        let guest = Guest::new(&mut memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
        let none = SingleBits(0);
        let args = (ComObject(this), none, none, Va::new(NAME), Va::new(0), EnumNumber(0), Va::new(0), Index(0), out());
        let answered = translate_color_glyph_run(Colors { table: &Held, files: &[], guest }, args);
        prop_assert!(answered.is_err());
        prop_assert_eq!(memory.get(&OUT).copied(), Some(if this == 1 { 0 } else { 0xAA }));
    }
}
