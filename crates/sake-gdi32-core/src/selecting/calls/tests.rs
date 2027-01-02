use proptest::prelude::*;
use sake_winapi::args::Hdc;
use sake_winapi::guest::Va;

use super::{Offered, SelectObject, Table, create_compatible_dc};
use crate::colorspace::ColorSpace;
use crate::colorspace::calls::{Selection, Spaces};
use crate::dc::Hgdi;
use crate::freeing::{self, Changed, Frees};
use crate::objects::Deletion;

const WINDOW_DC: u32 = 0x40;
const MEMORY_DC: u32 = 0x41;
const OBJECT: u32 = 0x80;
const OLD: u32 = 0x81;
const MADE: u32 = 0x90;

struct Fake {
    offered: Offered,
    picks: bool,
    orphans: Vec<Va>,
}

impl freeing::Table for Fake {
    fn deletion(&self, _: Hgdi) -> Deletion {
        Deletion::Missing
    }

    fn keep_deleted(&mut self, _: Hgdi) {}

    fn doom(&mut self, _: Hgdi) {}

    fn discard(&mut self, _: Hgdi) -> Option<Va> {
        None
    }

    fn holds_bitmap(&self, dc: Hgdi) -> Option<bool> {
        match dc.0 {
            WINDOW_DC => Some(false),
            MEMORY_DC => Some(true),
            _ => None,
        }
    }

    fn is_dead_dc(&self, _: Hgdi) -> bool {
        false
    }

    fn save_dc(&mut self, _: Hgdi) -> Option<u32> {
        None
    }

    fn restore_dc(&mut self, _: Hgdi, _: i32) -> Option<bool> {
        None
    }

    fn orphans(&mut self) -> Vec<Va> {
        core::mem::take(&mut self.orphans)
    }
}

impl Spaces for Fake {
    fn add_space(&mut self, _: ColorSpace) -> Option<Hgdi> {
        None
    }

    fn space(&self, _: Hgdi) -> Option<ColorSpace> {
        None
    }

    fn standard_space(&self) -> Hgdi {
        Hgdi(OLD)
    }

    fn first_profile_name(&mut self) -> bool {
        false
    }

    fn chosen(&self, _: Hgdi) -> Option<Hgdi> {
        None
    }

    fn has_profile(&self, _: Hgdi) -> bool {
        false
    }

    fn swap(&mut self, _: Selection) -> Option<Hgdi> {
        Some(Hgdi(OLD))
    }

    fn is_managed(&self, _: Hgdi) -> bool {
        false
    }

    fn delete_space(&mut self, _: Hgdi) -> Deletion {
        Deletion::Missing
    }
}

impl Table for Fake {
    fn offered(&self, _: Hgdi) -> Offered {
        self.offered
    }

    fn is_font(&self, _: Hgdi) -> bool {
        false
    }

    fn is_deleted(&self, _: Hgdi) -> bool {
        false
    }

    fn pick(&mut self, _: Hgdi, _: Hgdi) -> Option<Hgdi> {
        self.picks.then_some(Hgdi(OLD))
    }

    fn add_memory_dc(&mut self) -> Option<Hgdi> {
        Some(Hgdi(MADE))
    }
}

/// `Changed` の戻り値と、返すメモリの数。
fn shape(changed: &Changed) -> (u32, usize) {
    match changed {
        Changed::Answered(answer) => (answer.value, 0),
        Changed::Freed { value, bases } => (*value, bases.len()),
    }
}

proptest! {
    #[test]
    fn a_picked_tool_hands_back_the_old_one_with_the_orphans(orphans in 0_usize..4, picks in any::<bool>()) {
        let mut fake = Fake { offered: Offered::Tool, picks, orphans: vec![Va::new(0x5000); orphans] };
        let changed = SelectObject::change(&mut fake, (Hdc(MEMORY_DC), Hgdi(OBJECT))).map(|changed| shape(&changed));
        prop_assert_eq!(changed.ok(), picks.then_some((OLD, orphans)));
    }

    #[test]
    fn compatible_dcs_come_from_everything_but_memory_dcs(dc in proptest::sample::select(vec![0, WINDOW_DC, MEMORY_DC, OBJECT])) {
        let mut fake = Fake { offered: Offered::Unselectable, picks: false, orphans: Vec::new() };
        let made = create_compatible_dc(&mut fake, (Hdc(dc),)).map(|answer| answer.value);
        prop_assert_eq!(made.ok(), (dc == 0 || dc == WINDOW_DC).then_some(MADE));
    }
}

#[test]
fn what_cannot_be_selected_answers_without_picking() {
    for (offered, expected) in [(Offered::Deleted, 0), (Offered::Palette { stock: true }, 0), (Offered::Bitmap { owner: Some(Hgdi(WINDOW_DC)) }, 0), (Offered::ColorSpace, OLD)] {
        let mut fake = Fake { offered, picks: true, orphans: Vec::new() };
        let changed = SelectObject::change(&mut fake, (Hdc(MEMORY_DC), Hgdi(OBJECT)));
        assert!(changed.is_ok_and(|changed| shape(&changed) == (expected, 0)), "{offered:?}");
    }
    for offered in [Offered::Unselectable, Offered::Artwork, Offered::Palette { stock: false }] {
        let mut fake = Fake { offered, picks: true, orphans: Vec::new() };
        assert!(SelectObject::change(&mut fake, (Hdc(MEMORY_DC), Hgdi(OBJECT))).is_err(), "{offered:?}");
    }
}
