use std::rc::Rc;

use proptest::prelude::*;
use sake_image::{Block, Container, Kind, Meta};
use sake_ordered::BTreeMap;

use super::*;
use crate::object::Face;
use crate::source::Objects;
use sake_winapi::guest::Guest;
use crate::testing::word;

const THIS: u32 = 0x1000;
const OUT: u32 = 0x4000;
const COUNT: u32 = 0x5000;

fn table(entries: usize) -> Objects {
    let entry = || Entry::Block(Rc::new(Block { kind: Kind::Itxt, items: Vec::new(), broken: false, unread: None }));
    let meta = Meta { container: Container::Png, entries: std::iter::repeat_with(entry).take(entries).collect(), end: None };
    let source = Source { owner: 0x2000, picture: None, meta: Rc::new(meta), place: Place::Whole };
    let mut objects = Objects::default();
    objects.insert(Face::Names, THIS, Object::Names(Listing { source, at: 0, copied: false }));
    objects
}

fn lent<'a>(objects: &'a mut Objects, memory: &'a mut BTreeMap<u32, u8>) -> State<'a> {
    State { objects, guest: Guest::sole(memory), word: sake_winapi::word::Word::Narrow }
}

proptest! {
    #[test]
    fn every_block_is_named_in_order(entries in 0_usize..5, wanted in 0_u32..7) {
        let mut objects = table(entries);
        let mut memory: BTreeMap<u32, u8> = (OUT..OUT + 28).chain(COUNT..COUNT + 4).map(|at| (at, 0xcc)).collect();
        let args = (ComObject(THIS), Number(wanted), sake_winapi::portable::WordOut::narrow(Va::new(OUT)), Va::new(COUNT));
        let mut step = NextNames::start(lent(&mut objects, &mut memory), args);
        let mut names = Vec::new();
        while let Ok(Step::Ask(asked, next)) = step {
            let supplied = match asked {
                Wanted::Opened { .. } => Supplied::Opened(false),
                Wanted::Stir { .. } => Supplied::Stirred(Ok(())),
                Wanted::Fetch(_) => panic!("読んでいない塊は無い"),
                Wanted::Place(bytes) => {
                    names.push(bytes);
                    Supplied::Placed(Ok(u32::try_from(names.len()).unwrap()))
                }
            };
            step = NextNames::resume(lent(&mut objects, &mut memory), next, supplied);
        }
        let done = wanted.min(u32::try_from(entries).unwrap());
        let Ok(Step::Done(answer)) = step else { panic!("続きが残った") };
        prop_assert_eq!(answer.value, u32::from(done == 0 && wanted != 0));
        prop_assert_eq!(word(&memory, COUNT), done);
        prop_assert_eq!(names.len(), usize::try_from(done).unwrap());
        let plain: Vec<u8> = format!("/{}\0", Kind::Itxt.name()).bytes().flat_map(|byte| [byte, 0]).collect();
        let first = names.first().is_none_or(|name| *name == plain);
        prop_assert!(first);
        for at in 0..wanted {
            let slot = word(&memory, OUT.wrapping_add(at.wrapping_mul(4)));
            prop_assert_eq!(slot, if at < done { at.wrapping_add(1) } else { 0 });
        }
    }
}
