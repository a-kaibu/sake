use proptest::prelude::*;
use sake_winapi::alloc::Unmap;
use sake_winapi::args::{Hdc, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation as _, Step};

use super::{DeleteObject, Freeing, RestoreDc, Table, delete, save_dc};
use crate::dc::Hgdi;
use crate::objects::Deletion;

const DC: u32 = 0x40;
const DEAD: u32 = 0x41;
const BITS: u32 = 0x5000;

/// 一つの DC の積み場と、一つの消すオブジェクト。
struct Fake {
    deletion: Deletion,
    depth: u32,
    bits: Option<Va>,
    orphans: Vec<Va>,
}

impl Fake {
    fn new(deletion: Deletion) -> Self {
        Self { deletion, depth: 0, bits: Some(Va::new(BITS)), orphans: Vec::new() }
    }
}

impl Table for Fake {
    fn deletion(&self, _: Hgdi) -> Deletion {
        self.deletion
    }

    fn keep_deleted(&mut self, _: Hgdi) {}

    fn doom(&mut self, _: Hgdi) {}

    fn discard(&mut self, _: Hgdi) -> Option<Va> {
        self.bits.take()
    }

    fn holds_bitmap(&self, _: Hgdi) -> Option<bool> {
        None
    }

    fn is_dead_dc(&self, dc: Hgdi) -> bool {
        dc.0 == DEAD
    }

    fn save_dc(&mut self, dc: Hgdi) -> Option<u32> {
        (dc.0 == DC).then(|| {
            self.depth = self.depth.saturating_add(1);
            self.depth
        })
    }

    fn restore_dc(&mut self, dc: Hgdi, level: i32) -> Option<bool> {
        let level = u32::try_from(level).ok();
        (dc.0 == DC).then(|| match level.filter(|level| (1..=self.depth).contains(level)) {
            Some(level) => {
                self.depth = level.saturating_sub(1);
                true
            }
            None => false,
        })
    }

    fn orphans(&mut self) -> Vec<Va> {
        core::mem::take(&mut self.orphans)
    }
}

fn value<N>(step: &Step<Unmap, N>) -> Option<u32> {
    match step {
        Step::Done(answer) => Some(answer.value),
        Step::Ask(..) => None,
    }
}

proptest! {
    #[test]
    fn saved_depths_are_restored_once(saves in 1_u32..8, level in -10_i32..10) {
        let mut fake = Fake::new(Deletion::Remove);
        for depth in 1..=saves {
            let saved = save_dc(&mut fake, (Hdc(DC),)).map(|answer| answer.value);
            prop_assert_eq!(saved.ok(), Some(depth));
        }
        let restored = Freeing::<RestoreDc>::start(&mut fake, (Hdc(DC), Number(level.cast_unsigned()))).map(|step| value(&step));
        let expected = u32::from(u32::try_from(level).is_ok_and(|level| (1..=saves).contains(&level)));
        prop_assert_eq!(restored.ok(), Some(Some(expected)));
    }
}

#[test]
fn null_and_deleted_dcs_neither_save_nor_restore() {
    let mut fake = Fake::new(Deletion::Remove);
    for dc in [0, DEAD] {
        assert!(save_dc(&mut fake, (Hdc(dc),)).is_ok_and(|answer| answer.value == 0));
        assert!(Freeing::<RestoreDc>::start(&mut fake, (Hdc(dc), Number(1))).is_ok_and(|step| value(&step) == Some(0)));
    }
}

#[test]
fn restoring_frees_orphans_before_answering() {
    let mut fake = Fake::new(Deletion::Remove);
    fake.depth = 1;
    fake.orphans = vec![Va::new(BITS)];
    let step = Freeing::<RestoreDc>::start(&mut fake, (Hdc(DC), Number(1)));
    let Ok(Step::Ask(Unmap(bases), next)) = step else { panic!("返す頼みが無い") };
    assert_eq!(bases, [Va::new(BITS)]);
    assert!(Freeing::<RestoreDc>::resume(&mut fake, next, ()).is_ok_and(|step| value(&step) == Some(1)));
}

#[test]
fn removing_a_dib_frees_its_bits_and_keeping_does_not() {
    let mut fake = Fake::new(Deletion::Remove);
    let step = Freeing::<DeleteObject>::start(&mut fake, (Hgdi(9),));
    let Ok(Step::Ask(Unmap(bases), next)) = step else { panic!("返す頼みが無い") };
    assert_eq!(bases, [Va::new(BITS)]);
    assert!(Freeing::<DeleteObject>::resume(&mut fake, next, ()).is_ok_and(|step| value(&step) == Some(1)));
    for (deletion, expected) in [(Deletion::Keep, 1), (Deletion::Doom, 1), (Deletion::Untouched, 1), (Deletion::Missing, 0)] {
        let mut fake = Fake::new(deletion);
        assert!(Freeing::<DeleteObject>::start(&mut fake, (Hgdi(9),)).is_ok_and(|step| value(&step) == Some(expected)));
        assert!(fake.bits.is_some());
    }
}

proptest! {
    #[test]
    fn only_removal_hands_back_the_bits(chosen in 0_usize..6) {
        let cases = [(Deletion::Remove, 1, true), (Deletion::Destroy, 0, true), (Deletion::Keep, 1, false), (Deletion::Doom, 1, false), (Deletion::Untouched, 1, false), (Deletion::Missing, 0, false)];
        let Some((deletion, value, freed)) = cases.get(chosen).copied() else { return Ok(()) };
        let mut fake = Fake::new(deletion);
        let deleted = delete(&mut fake, Hgdi(9));
        prop_assert!(deleted.is_ok_and(|done| done.value == value && done.bases.is_empty() != freed));
        prop_assert_eq!(fake.bits.is_none(), freed);
    }
}
