//! 色表の読み書きの性質。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::dash::ChosenPen;
use crate::dc::Attributes;
use crate::state::{ChosenFont, Made, Surface};

const DC: u32 = 5;
const BITMAP: Hgdi = Hgdi(7);
const AT: u32 = 0x1000;

struct Model(DcState);

impl Model {
    fn new() -> Model {
        let surface = Surface::Bitmap(BITMAP);
        Model(DcState::new(Made { surface, brush: Hgdi(1), palette: Hgdi(2), pen: ChosenPen::new(Hgdi(3)), attributes: Attributes::new(Hgdi(8)), font: ChosenFont::new(Hgdi(4)), system: None }))
    }
}

impl Table for Model {
    fn state(&self, dc: Hgdi) -> Option<&DcState> {
        (dc == Hgdi(DC)).then_some(&self.0)
    }

    fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap> {
        (handle == BITMAP).then_some(&Bitmap::Default)
    }

    fn palette_mut(&mut self, _: Hgdi) -> Option<&mut Vec<Quad>> {
        None
    }
}

fn process() -> ProcessId {
    ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

proptest! {
    #[test]
    fn the_default_bitmap_has_black_and_white(start in 0_u32..2, count in 1_u32..5) {
        let mut table = Model::new();
        let mut memory: BTreeMap<u32, u8> = (AT..AT.saturating_add(8)).map(|at| (at, 0xEE)).collect();
        let lent = Colors { table: &mut table, guest: Guest::new(&mut memory, process()) };
        let got = get_dib_color_table(lent, (Hdc(DC), Number(start), DataLength(count), Va::new(AT))).map(|answer| answer.value);
        let shown = count.min(2_u32.saturating_sub(start));
        prop_assert_eq!(got, Ok(shown));
        let want: Vec<u8> = MONO_TABLE.iter().skip(host_len(start)).take(host_len(count)).flat_map(|quad| quad.bytes()).collect();
        prop_assert_eq!(memory.values().copied().take(want.len()).collect::<Vec<_>>(), want);
    }

    #[test]
    fn only_a_dib_with_a_table_can_be_set(dc in prop_oneof![Just(DC), any::<u32>()], count in any::<u32>()) {
        let mut table = Model::new();
        let mut memory = BTreeMap::new();
        let lent = Colors { table: &mut table, guest: Guest::new(&mut memory, process()) };
        let got = set_dib_color_table(lent, (Hdc(dc), Number(0), DataLength(count), Va::new(AT)));
        let case = if dc == DC { Gdi32Case::DibWithoutColorTable } else { Gdi32Case::NotDc };
        prop_assert_eq!(got, Err(Halt::Refused(case.into())));
    }
}
