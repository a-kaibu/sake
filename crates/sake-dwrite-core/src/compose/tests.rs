use proptest::prelude::*;
use sake_winapi::step::Halt;

use super::*;
use crate::collections::Model;
use crate::collections::{self};
use crate::fallback::{Tongue, WESTERN_FALLBACK};
use crate::fonts::Look;
use crate::layout::state::Compatible;
use crate::layout::tests::one;
use crate::mapping;
use sake_winapi::args::ComObject;

/// 何も持たない表。
struct Empty;

impl collections::Table for Empty {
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

impl mapping::Table for Empty {
    fn fallback_factory(&self, _: ComObject) -> Option<u32> {
        None
    }

    fn renewed(&self, _: u32) -> Option<bool> {
        None
    }
}

fn setting() -> Setting<'static> {
    Setting { table: &Empty, fallbacks: &WESTERN_FALLBACK, user: Tongue::Other, machine: &crate::fonts::WESTERN, files: &[], page: CodePage::Western }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn conflicting_directions_are_reported(reading in 0_u32..4, flow in 0_u32..4, length in 0_usize..8) {
        let mut layout = one(length).0;
        layout.format.choices.set(Choice::Reading, reading);
        layout.format.choices.set(Choice::Flow, flow);
        let conflicting = (reading >= 2) != (flow >= 2);
        prop_assert_eq!(conflicts(&layout), conflicting);
        if conflicting {
            prop_assert_eq!(composed(&setting(), &layout), Ok(Err(0x8898_500B)));
        }
    }

    #[test]
    fn a_pixel_ratio_that_is_not_positive_is_invalid(scale in -8.0_f32..=0.0, length in 0_usize..8) {
        let mut layout = one(length).0;
        layout.compatible = Some(Compatible { scale, matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], natural: false });
        prop_assert_eq!(composed(&setting(), &layout), Ok(Err(0x8007_0057)));
    }

    #[test]
    fn plain_text_is_not_analysed(length in 0_usize..8) {
        prop_assert!(!is_analysed(&one(length).0));
    }

    #[test]
    fn a_layout_of_an_unknown_factory_is_refused(length in 1_usize..8) {
        let found = composed(&setting(), &one(length).0);
        prop_assert!(matches!(found, Err(Halt::Refused(_))));
    }
}
