use proptest::prelude::*;
use sake_winapi::args::{Bool32, ComObject, DataLength, SingleBits};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Operation, Step};

use super::*;
use crate::collections::tests::every_font;
use crate::faces::calls::tests::{Held, OUT, glyphs, memory};
use crate::fonts::Look;

/// 1.0 より大きい正の大きさの語。
const EM: u32 = 0x4140_0000;

fn args(count: u32, sink: u32) -> Args {
    (ComObject(3), SingleBits(EM), Va::new(OUT), Va::new(0), Va::new(0), DataLength(count), Bool32(0), Bool32(0), ComObject(sink))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    #[test]
    fn a_run_without_a_sink_is_invalid(count in 0_u32..8, look in 0_usize..every_font().len()) {
        let held = Held(Look { row: every_font()[look], added: 0 });
        let mut memory = memory();
        let step = GetGlyphRunOutline::start(glyphs(&held, &[], &mut memory), args(count, 0));
        prop_assert_eq!(step, Ok(Step::Done(Answer::new(E_INVALIDARG))));
    }

    #[test]
    fn no_glyphs_draw_nothing(sink in 1_u32.., look in 0_usize..every_font().len()) {
        let held = Held(Look { row: every_font()[look], added: 0 });
        let mut memory = memory();
        let step = GetGlyphRunOutline::start(glyphs(&held, &[], &mut memory), args(0, sink));
        prop_assert_eq!(step, Ok(Step::Done(Answer::new(S_OK))));
    }
}
