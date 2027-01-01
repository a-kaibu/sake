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

    fn depth(&mut self) -> Result<usize, Halt> {
        Ok(0)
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

/// WMF `bytes` を 1 つ持つ描き先。
struct Held {
    table: Table,
    bytes: Option<Vec<u8>>,
    dc: bool,
}

impl Player for Held {
    fn apply(&mut self, command: &Command) -> Result<(), Halt> {
        self.table.apply(command)
    }

    fn create(&mut self, object: Made) -> Result<Hgdi, Halt> {
        self.table.create(object)
    }

    fn selected(&mut self) -> Result<Selected, Halt> {
        self.table.selected()
    }

    fn depth(&mut self) -> Result<usize, Halt> {
        self.table.depth()
    }

    fn select(&mut self, object: Hgdi) -> Result<(), Halt> {
        self.table.select(object)
    }

    fn delete(&mut self, object: Hgdi) {
        self.table.delete(object);
    }
}

impl Stage for Held {
    fn windows_bytes(&self, _: Hgdi) -> Option<&[u8]> {
        self.bytes.as_deref()
    }

    fn is_dc(&mut self) -> bool {
        self.dc
    }
}

proptest! {
    #[test]
    fn playing_a_file_answers_by_its_kind(bytes in proptest::option::of(proptest::collection::vec(any::<u8>(), 0..40)), dc in any::<bool>()) {
        let table = Table { next: 10, alive: Vec::new(), now: Selected { pen: PEN, brush: BRUSH } };
        let mut stage = Held { table, bytes: bytes.clone(), dc };
        if let Ok(done) = answer(&mut stage, PEN) {
            prop_assert!(done.value == 0 || done.value == 1);
            prop_assert!(done.value == 0 || (dc && bytes.is_some()));
        }
    }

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
