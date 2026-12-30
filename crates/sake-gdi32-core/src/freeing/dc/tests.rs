use proptest::prelude::*;
use sake_ordered::BTreeSet;
use sake_winapi::alloc::Unmap;
use sake_winapi::args::RecordableDc;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation as _, Step};

use super::{DeleteDc, Deleting, Devices};
use crate::dc::Hgdi;
use crate::display::Display;
use crate::freeing::{Table, Unmapped};
use crate::metafile::Format;
use crate::objects::Deletion;

const DC: u32 = 7;

#[derive(Default)]
struct Model {
    format: Option<Format>,
    display: Option<Display>,
    dead: bool,
    bitmap: Option<bool>,
    orphans: Vec<Va>,
    gone: Vec<u32>,
}

impl Table for Model {
    fn deletion(&self, _: Hgdi) -> Deletion {
        Deletion::Missing
    }

    fn keep_deleted(&mut self, _: Hgdi) {}

    fn doom(&mut self, _: Hgdi) {}

    fn discard(&mut self, _: Hgdi) -> Option<Va> {
        None
    }

    fn holds_bitmap(&self, _: Hgdi) -> Option<bool> {
        self.bitmap
    }

    fn is_dead_dc(&self, _: Hgdi) -> bool {
        self.dead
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

impl Devices for Model {
    fn recording_format(&self, _: Hgdi) -> Option<Format> {
        self.format
    }

    fn abandon_metafile(&mut self, dc: Hgdi) {
        self.gone.push(dc.0);
    }

    fn display_of(&self, _: Hgdi) -> Option<Display> {
        self.display
    }

    fn delete_display(&mut self, dc: Hgdi) {
        self.gone.push(dc.0);
    }

    fn retire_dc(&mut self, dc: Hgdi) {
        self.gone.push(dc.0);
    }
}

fn delete(table: &mut Model, recording: &mut BTreeSet<u32>) -> Result<Step<Unmap, Unmapped>, Halt> {
    DeleteDc::start(Deleting { table, recording }, (RecordableDc(DC),))
}

fn value(step: &Result<Step<Unmap, Unmapped>, Halt>) -> Option<u32> {
    match step {
        Ok(Step::Done(answer)) => Some(answer.value),
        _ => None,
    }
}

proptest! {
    #[test]
    fn a_memory_dc_is_retired_and_its_orphans_are_returned(bases in proptest::collection::vec(1u32.., 0..3)) {
        let orphans: Vec<Va> = bases.iter().copied().map(Va::new).collect();
        let mut model = Model { bitmap: Some(true), orphans: orphans.clone(), ..Model::default() };
        let done = delete(&mut model, &mut BTreeSet::new());
        prop_assert_eq!(&model.gone, &vec![DC]);
        match done {
            Ok(Step::Ask(Unmap(asked), next)) => {
                prop_assert_eq!(asked, orphans);
                let lent = Deleting { table: &mut model, recording: &mut BTreeSet::new() };
                let resumed = DeleteDc::resume(lent, next, ());
                prop_assert_eq!(value(&resumed), Some(1));
            }
            other => {
                prop_assert!(orphans.is_empty());
                prop_assert_eq!(value(&other), Some(1));
            }
        }
    }

    #[test]
    fn an_enhanced_metafile_stops_being_recorded(others in proptest::collection::vec(100u32..200, 0..3)) {
        let mut recording: BTreeSet<u32> = others.iter().copied().chain([DC]).collect();
        let mut model = Model { format: Some(Format::Enhanced), ..Model::default() };
        prop_assert_eq!(value(&delete(&mut model, &mut recording)), Some(1));
        prop_assert!(!recording.contains(&DC));
        prop_assert!(others.iter().all(|dc| recording.contains(dc)));
    }
}

#[test]
fn the_dcs_that_stay_answer_false() {
    let windows = Model { format: Some(Format::Windows), ..Model::default() };
    let released = Model { display: Some(Display::Released), ..Model::default() };
    let dead = Model { dead: true, ..Model::default() };
    for mut model in [windows, released, dead] {
        assert_eq!(value(&delete(&mut model, &mut BTreeSet::new())), Some(0));
        assert!(model.gone.is_empty());
    }
}

#[test]
fn a_window_dc_and_a_non_dc_are_refused() {
    for bitmap in [None, Some(false)] {
        let mut model = Model { bitmap, ..Model::default() };
        assert!(matches!(delete(&mut model, &mut BTreeSet::new()), Err(Halt::Refused(_))));
    }
}
