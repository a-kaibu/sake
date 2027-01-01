//! 再生の順と、オブジェクトの表の性質。

use proptest::prelude::*;
use sake_winapi::step::Halt;

use super::records::{BrushRecord, Command, Made, PenRecord, Program, Step};
use super::*;

const PEN: Hgdi = Hgdi(1);
const BRUSH: Hgdi = Hgdi(2);

/// 作ったオブジェクトと選んでいる物を覚える描き先。
struct Table {
    next: u32,
    alive: Vec<Hgdi>,
    now: Selected,
}

impl Player for Table {
    fn apply(&mut self, _: &Command) -> Result<(), Halt> {
        Ok(())
    }

    fn create(&mut self, _: Made) -> Result<Hgdi, Halt> {
        self.next = self.next.saturating_add(1);
        let object = Hgdi(self.next);
        self.alive.push(object);
        Ok(object)
    }

    fn selected(&mut self) -> Result<Selected, Halt> {
        Ok(self.now)
    }

    fn select(&mut self, object: Hgdi) -> Result<(), Halt> {
        if object == PEN {
            self.now.pen = object;
        } else if object == BRUSH {
            self.now.brush = object;
        } else {
            self.now.pen = object;
        }
        Ok(())
    }

    fn delete(&mut self, object: Hgdi) {
        self.alive.retain(|&kept| kept != object);
    }
}

fn steps() -> impl Strategy<Value = Step> {
    let pen = Made::Pen(PenRecord { style: 0, width: 1, color: 0 });
    let brush = Made::Brush(BrushRecord { style: 0, color: 0, hatch: 0 });
    prop_oneof![Just(Step::Create(pen)), Just(Step::Create(brush)), (0..4_u16).prop_map(Step::Select), (0..4_u16).prop_map(Step::Delete), Just(Step::Apply(Command::Save))]
}

proptest! {
    #[test]
    fn playing_leaves_the_selection_and_no_objects(list in proptest::collection::vec(steps(), 0..12)) {
        let mut table = Table { next: 10, alive: Vec::new(), now: Selected { pen: PEN, brush: BRUSH } };
        let played = play(&mut table, &Program { objects: 4, steps: list });
        prop_assert_eq!(table.now, Selected { pen: PEN, brush: BRUSH });
        if played.is_ok() {
            prop_assert!(table.alive.is_empty());
        }
    }
}
