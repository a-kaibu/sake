use proptest::prelude::*;
use sake_winapi::args::{Coord, RecordableDc};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Pens, Positions, get_current_position_ex, move_to_ex};
use crate::dash::ChosenPen;
use crate::dc::{Attributes, Hgdi};
use crate::metafile::{Drawing, Recording};
use crate::state::{ChosenFont, DcState, Made, Surface};
use crate::testing::Placed;

const DC: u32 = 7;
const META: u32 = 9;
const OUT: u32 = 0x1000;

struct Model {
    state: DcState,
    meta: Recording,
}

impl Model {
    fn new(meta: Recording) -> Self {
        let made = Made { surface: Surface::Screen, brush: Hgdi(1), palette: Hgdi(2), pen: ChosenPen::new(Hgdi(3)), attributes: Attributes::new(Hgdi(8)), font: ChosenFont::new(Hgdi(4)), system: None };
        Self { state: DcState::new(made), meta }
    }
}

impl Pens for Model {
    fn recording(&mut self, dc: Hgdi) -> Option<&mut Recording> {
        (dc.0 == META).then_some(&mut self.meta)
    }

    fn state_mut(&mut self, dc: Hgdi) -> Option<&mut DcState> {
        (dc.0 == DC).then_some(&mut self.state)
    }
}

fn windows() -> Model {
    Model::new(Recording::Windows(Drawing::default()))
}

fn buffer() -> Placed {
    Placed((OUT..).zip([0xAA; 8]).collect())
}

fn moved(model: &mut Model, memory: &mut Placed, dc: u32, to: (i32, i32), old: u32) -> Result<Answer, Halt> {
    let lent = Positions { dcs: model, guest: Guest::sole(memory) };
    move_to_ex(lent, (RecordableDc(dc), Coord(to.0), Coord(to.1), Va::new(old)))
}

fn asked(model: &mut Model, memory: &mut Placed, dc: u32) -> Result<Answer, Halt> {
    let lent = Positions { dcs: model, guest: Guest::sole(memory) };
    get_current_position_ex(lent, (RecordableDc(dc), Va::new(OUT)))
}

fn point(memory: &mut Placed) -> Result<[u32; 2], Halt> {
    Guest::sole(memory).words::<2>(Va::new(OUT))
}

proptest! {
    #[test]
    fn a_move_is_read_back_and_returns_the_previous_point(first in any::<(i32, i32)>(), second in any::<(i32, i32)>()) {
        let (mut model, mut memory) = (windows(), buffer());
        prop_assert_eq!(moved(&mut model, &mut memory, DC, first, 0), Ok(Answer::new(1)));
        prop_assert_eq!(moved(&mut model, &mut memory, DC, second, OUT), Ok(Answer::new(1)));
        prop_assert_eq!(point(&mut memory), Ok([first.0.cast_unsigned(), first.1.cast_unsigned()]));
        prop_assert_eq!(asked(&mut model, &mut memory, DC), Ok(Answer::new(1)));
        prop_assert_eq!(point(&mut memory), Ok([second.0.cast_unsigned(), second.1.cast_unsigned()]));
    }

    #[test]
    fn a_windows_metafile_keeps_the_position_to_itself(to in any::<(i32, i32)>()) {
        let (mut model, mut memory) = (windows(), buffer());
        prop_assert_eq!(moved(&mut model, &mut memory, META, to, OUT), Ok(Answer::new(1)));
        prop_assert_eq!(point(&mut memory), Ok([0xAAAA_AAAA; 2]));
        prop_assert_eq!(asked(&mut model, &mut memory, META).map(|answer| answer.value), Ok(0));
    }
}

#[test]
fn a_null_dc_fails_the_move_and_refuses_the_question() {
    let (mut model, mut memory) = (windows(), buffer());
    assert_eq!(moved(&mut model, &mut memory, 0, (1, 2), 0).map(|answer| answer.value), Ok(0));
    assert!(matches!(asked(&mut model, &mut memory, 0), Err(Halt::Refused(_))));
}
