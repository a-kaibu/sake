use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::factory::makers::tests::{OUT, memory, out};
use crate::format::Design;
use crate::locales::names::Found;

/// 工場は 1、形式は 2。
struct Held(Format);

impl Factories for Held {
    fn is_factory(&self, ComObject(this): ComObject) -> bool {
        this == 1
    }

    fn find_name(&mut self, _: &[u16]) -> Found {
        Found::Unknown
    }
}

impl Table for Held {
    fn format(&self, ComObject(this): ComObject) -> Option<&Format> {
        (this == 2).then_some(&self.0)
    }
}

fn held(sign: u32) -> Held {
    let design = Design { weight: 400, style: 0, stretch: 5, size: 12.0_f32.to_bits() };
    let mut format = Format::new(3, Vec::new(), Vec::new(), design);
    format.sign = sign;
    Held(format)
}

fn makes<'a>(table: &'a mut Held, memory: &'a mut BTreeMap<u32, u8>) -> Makes<'a> {
    Makes { table, guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_layout_needs_a_string_and_a_format(string in prop_oneof![Just(0), Just(OUT)], format in prop_oneof![Just(0), Just(2)], sign in 0_u32..3) {
        let (mut table, mut memory) = (held(sign), memory());
        let width = SingleBits(100.0_f32.to_bits());
        let args = (ComObject(1), Va::new(string), DataLength(2), ComObject(format), width, width, out());
        let step = CreateTextLayout::start(makes(&mut table, &mut memory), args).unwrap();
        match step {
            Step::Done(answer) => prop_assert!(format == 0 && answer.value == E_INVALIDARG),
            Step::Ask(Laid::Thrown, _) => prop_assert_eq!(string, 0),
            Step::Ask(Laid::Layout(layout), placed) => {
                prop_assert_eq!(layout.factory, 1);
                prop_assert_eq!(placed, Placed::Written { out: out(), sign });
                let next = CreateTextLayout::resume(makes(&mut table, &mut memory), placed, 7).unwrap();
                prop_assert_eq!(matches!(next, Step::Ask(Laid::Sign(asked), _) if asked == sign), sign != 0);
                prop_assert_eq!(memory.get(&OUT).copied(), Some(7));
            }
            Step::Ask(Laid::Sign(_) | Laid::Ellipsis(_), _) => prop_assert!(false),
        }
    }

    #[test]
    fn a_gdi_layout_needs_a_scale(scale in any::<u32>()) {
        let (mut table, mut memory) = (held(0), memory());
        let width = SingleBits(100.0_f32.to_bits());
        let args = (ComObject(1), Va::new(OUT), DataLength(2), ComObject(2), width, width, SingleBits(scale), Va::new(0), Bool32(0), out());
        let step = CreateGdiCompatibleTextLayout::start(makes(&mut table, &mut memory), args).unwrap();
        prop_assert_eq!(matches!(step, Step::Done(_)), f32::from_bits(scale).is_nan());
    }

    #[test]
    fn an_ellipsis_sign_needs_a_format(format in prop_oneof![Just(0), Just(2)]) {
        let (mut table, mut memory) = (held(0), memory());
        let step = CreateEllipsisTrimmingSign::start(makes(&mut table, &mut memory), (ComObject(1), ComObject(format), out())).unwrap();
        prop_assert_eq!(matches!(step, Step::Done(answer) if answer.value == E_INVALIDARG), format == 0);
        prop_assert_eq!(memory.get(&OUT).copied(), Some(0));
    }
}
