use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::interfaces::iids::TEXT_RENDERER;
use crate::tests::{put, words};

/// 番地 1 の物の参照の数。
struct One(u32);

impl References for One {
    fn add_ref(&mut self, at: u32) -> Result<u32, Halt> {
        if at != 1 && at != 3 {
            return Err(refused(D2d1Case::NotObject));
        }
        self.0 = self.0.wrapping_add(1);
        Ok(self.0)
    }
}

impl Faces for One {
    fn class(&self, at: u32) -> Option<Class> {
        match at {
            1 => Some(Class::Factory),
            3 => Some(Class::Renderer),
            _ => None,
        }
    }

    fn face(&self, _at: u32, face: Face) -> Option<u32> {
        (face == Face::Main).then_some(1)
    }
}

/// 番地 0x100 に IID `iid`、0x200 に出力先を置いたメモリ。
fn memory(iid: u128) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (0x100..0x204).map(|at| (at, 0xFF)).collect();
    Guest::sole(&mut memory).write(Va::new(0x100), &iid.to_le_bytes()).unwrap();
    memory
}

#[test]
fn an_interface_is_found_or_made() {
    let (mut objects, mut known) = (One(1), memory(UNKNOWN));
    let out = WordOut::narrow(Va::new(0x200));
    let querying = Querying { objects: &mut objects, guest: Guest::sole(&mut known) };
    assert_eq!(QueryInterface::start(querying, (ComObject(1), Va::new(0x100), out)), Ok(Step::Done(Answer::new(S_OK))));
    assert_eq!((words(&mut known, 0x200, 1), objects.0), (vec![1], 2));
    let mut other = memory(crate::interfaces::MULTITHREAD);
    let querying = Querying { objects: &mut objects, guest: Guest::sole(&mut other) };
    let showing = Showing { this: 1, class: Class::Factory, face: Face::Multithread };
    assert_eq!(QueryInterface::start(querying, (ComObject(1), Va::new(0x100), out)), Ok(Step::Ask(showing, out)));
    let querying = Querying { objects: &mut objects, guest: Guest::sole(&mut other) };
    assert_eq!(QueryInterface::resume(querying, out, 1), Ok(Step::Done(Answer::new(S_OK))));
    let mut refused_iid = memory(TEXT_RENDERER);
    let querying = Querying { objects: &mut objects, guest: Guest::sole(&mut refused_iid) };
    assert!(QueryInterface::start(querying, (ComObject(1), Va::new(0x100), out)).is_err());
    assert_eq!(asked(&objects, 2, [0; 16]), Err(refused(D2d1Case::NotObject)));
}

#[test]
fn the_text_renderer_answers_three() {
    let mut objects = One(1);
    for (this, iid, code, written) in [(3, TEXT_RENDERER, S_OK, 3), (3, 0, E_NOINTERFACE, 0)] {
        objects.0 = 2;
        let mut memory = memory(iid);
        put(&mut memory, 0x200, &[9]);
        let querying = Querying { objects: &mut objects, guest: Guest::sole(&mut memory) };
        assert_eq!(query_renderer(querying, (ComObject(this), Va::new(0x100), Va::new(0x200))), Ok(Answer::new(code)));
        assert_eq!(words(&mut memory, 0x200, 1), [written]);
    }
}

proptest! {
    #[test]
    fn each_call_counts_one(before in 0..1000u32, calls in 1..8u32) {
        let mut objects = One(before);
        for call in 1..=calls {
            let answer = add_ref(Counting { objects: &mut objects }, (ComObject(1),));
            prop_assert_eq!(answer, Ok(Answer::new(before.wrapping_add(call))));
        }
        let other = add_ref(Counting { objects: &mut objects }, (ComObject(2),));
        prop_assert!(other.is_err());
    }

    #[test]
    fn a_renderer_counts_only_what_it_answers(iid in any::<u128>(), before in 0..1000u32) {
        let mut objects = One(before);
        let mut memory = memory(iid);
        let querying = Querying { objects: &mut objects, guest: Guest::sole(&mut memory) };
        let answer = query_renderer(querying, (ComObject(3), Va::new(0x100), Va::new(0x200))).unwrap();
        let answered = [UNKNOWN, crate::interfaces::iids::PIXEL_SNAPPING, TEXT_RENDERER].contains(&iid);
        let expected = if answered { (S_OK, 3, before.wrapping_add(1)) } else { (E_NOINTERFACE, 0, before) };
        prop_assert_eq!((answer, words(&mut memory, 0x200, 1), objects.0), (Answer::new(expected.0), vec![expected.1], expected.2));
    }
}
