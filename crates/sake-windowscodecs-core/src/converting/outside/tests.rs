use proptest::prelude::*;
use sake_image::{Format, Size};
use sake_winapi::guest::Va;
use sake_winapi::step::Step;

use super::*;
use crate::object::{Face, Object};
use crate::source::Objects;
use crate::testing::{sized_bgr, SOURCE, holding, source_answered, source_memory};

const THIS: u32 = 0x3000;

proptest! {
    #[test]
    fn a_source_of_the_same_format_is_held_three_times(width in 1_u32..64, height in 1_u32..64) {
        let size = Size { width, height };
        let mut memory = source_memory();
        let mut objects = Objects::default();
        objects.insert(Face::Converter, THIS, Object::Converter(Converter::New));
        let asked = Asked { dither: 0, palette: 0, threshold: 0.0, kind: 0 };
        let init = Init { this: THIS, source: SOURCE, format: Va::new(0x100), asked, chosen: 0 };
        let mut slots = Vec::new();
        let mut step = start(holding(&mut objects, &mut memory), init);
        let value = loop {
            match step.unwrap() {
                Step::Done(answer) => break answer.value,
                Step::Ask(wanted, next) => {
                    let supplied = match wanted {
                        Wanted::Call(invoke) => Supplied::Returned(source_answered(&invoke, &mut slots, 0, |slot, at, len| sized_bgr(size, slot, at, len))),
                        Wanted::Format(_) => Supplied::Format(Ok(Format::Bgr32)),
                        Wanted::Object(_) | Wanted::Inked | Wanted::Sample { .. } | Wanted::Drop(_) => return Err(TestCaseError::fail("使わない頼み")),
                    };
                    step = resume(holding(&mut objects, &mut memory), next, supplied);
                }
            }
        };
        prop_assert_eq!(value, 0);
        prop_assert_eq!(slots, vec![0, 4, 3, 1, 1, 1]);
        let Some(Object::Converter(converter)) = objects.kind_ref(THIS) else { return Err(TestCaseError::fail("変換器")) };
        prop_assert_eq!(converter.outside(), Some((SOURCE, OUTSIDE_HOLDS)));
    }
}
