//! 標準のオブジェクトと DC の選んでいるオブジェクトの答え、ガンマの表の書き出し。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::dash::ChosenPen;
use crate::dc::Attributes;
use crate::state::{ChosenFont, Made, Surface};

const SHOWN: Hgdi = Hgdi(0x40);
const DEAD: Hgdi = Hgdi(0x41);
const ABSENT: u32 = 9;
const STOCKED: u32 = 7;

struct Model(DcState);

impl Model {
    fn new(picked: [u32; 4]) -> Model {
        let [brush, palette, pen, font] = picked.map(Hgdi);
        Model(DcState::new(Made { surface: Surface::Screen, brush, palette, pen: ChosenPen::new(pen), attributes: Attributes::new(Hgdi(8)), font: ChosenFont::new(font), system: None }))
    }
}

impl Table for Model {
    fn state(&self, dc: Hgdi) -> Option<&DcState> {
        (dc == SHOWN).then_some(&self.0)
    }

    fn dead(&self, dc: Hgdi) -> bool {
        dc == DEAD
    }

    fn stock(&self, index: u32) -> Option<Hgdi> {
        (index == STOCKED).then_some(Hgdi(0x1000_0007))
    }

    fn absent_stock(&self, index: u32) -> bool {
        index == ABSENT
    }
}

proptest! {
    #[test]
    fn stock_objects_follow_the_table(index in prop_oneof![Just(ABSENT), Just(STOCKED), any::<u32>()]) {
        let got = get_stock_object(&mut Model::new([1, 2, 3, 4]), (Index(index),));
        match index {
            ABSENT => prop_assert_eq!(got, Ok(Answer::new(0))),
            STOCKED => prop_assert_eq!(got, Ok(Answer::new(0x1000_0007))),
            _ => prop_assert_eq!(got, Err(Halt::Refused(Gdi32Case::UnmeasuredIndex.into()))),
        }
    }

    #[test]
    fn the_current_object_is_the_selected_one(picked in any::<[u32; 4]>(), kind in 0_u32..20, dc in prop_oneof![Just(0), Just(SHOWN.0), Just(DEAD.0)]) {
        let got = get_current_object(&mut Model::new(picked), (Hdc(dc), ValueType(kind)));
        let [brush, palette, pen, font] = picked;
        if dc == 0 {
            prop_assert_eq!(got, Ok(Answer::fail(WinError::INVALID_HANDLE, 0)));
        } else if dc == DEAD.0 {
            prop_assert_eq!(got, Ok(Answer::new(0)));
        } else if kind == OBJ_BITMAP {
            prop_assert_eq!(got, Err(Halt::Refused(Gdi32Case::DcWithoutBitmap.into())));
        } else {
            let chosen = [(OBJ_PEN, pen), (OBJ_BRUSH, brush), (OBJ_PAL, palette), (OBJ_FONT, font), (OBJ_COLORSPACE, 8)];
            let want = chosen.iter().find(|(number, _)| *number == kind).map_or(0, |(_, handle)| *handle);
            prop_assert_eq!(got, Ok(Answer::new(want)));
        }
    }

    #[test]
    fn the_gamma_ramp_is_written_whole(dc in prop_oneof![Just(SHOWN.0), Just(0)]) {
        let table = Model::new([1, 2, 3, 4]);
        let mut memory: BTreeMap<u32, u8> = BTreeMap::new();
        memory.extend((0..1536).map(|at| (at, 0)));
        let got = get_device_gamma_ramp(Ramp { table: &table, guest: Guest::new(&mut memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }, (Hdc(dc), Va::new(0)));
        if dc == SHOWN.0 {
            prop_assert_eq!(got, Ok(Answer::fail(WinError::SUCCESS, TRUE)));
            prop_assert_eq!(memory.values().copied().collect::<Vec<_>>(), gamma_ramp());
        } else {
            prop_assert_eq!(got, Err(Halt::Refused(Gdi32Case::NotDc.into())));
        }
    }
}
