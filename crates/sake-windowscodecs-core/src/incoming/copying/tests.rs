use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Step};

use super::{Copying, Goal, Look, Next, State, Supplied, look, resume, start};
use crate::refusal::{Refusal, code};
use crate::source::Objects;
use crate::source::pixels::Call;
use crate::testing::guest;

proptest! {
    #[test]
    fn other_objects_are_not_copied_from_a_stream(this in any::<u32>(), rect in any::<u32>(), out in any::<u32>()) {
        let (mut objects, mut memory) = (Objects::default(), BTreeMap::new());
        let call = Call { this, rect: Va::new(rect), stride: 4, size: 4, out: Va::new(out) };
        let step = start(State { objects: &mut objects, guest: guest(&mut memory), word: sake_winapi::word::Word::Narrow }, call).unwrap();
        prop_assert!(step.is_none());
    }

    #[test]
    fn a_null_answer_place_is_refused(this in any::<u32>(), number in any::<u32>()) {
        let (mut objects, mut memory) = (Objects::default(), BTreeMap::new());
        for goal in [Goal::Count, Goal::Frame(number)] {
            let asked = Look { this, goal, out: sake_winapi::portable::WordOut::narrow(Va::new(0)) };
            let step = look(State { objects: &mut objects, guest: guest(&mut memory), word: sake_winapi::word::Word::Narrow }, asked).unwrap();
            let refused = Answer::new(code(Refusal::InvalidArgument));
            prop_assert!(matches!(step, Step::Done(answer) if answer == refused));
        }
    }

    #[test]
    fn a_missing_block_is_out_of_memory(this in any::<u32>(), stream in any::<u32>(), len in any::<u32>()) {
        let (mut objects, mut memory) = (Objects::default(), BTreeMap::new());
        let next = Next::Allocated(Box::new(Copying::at(this, stream, Va::new(4))), len);
        let step = resume(State { objects: &mut objects, guest: guest(&mut memory), word: sake_winapi::word::Word::Narrow }, next, Supplied::Block(None)).unwrap();
        let refused = Answer::new(code(Refusal::OutOfMemory));
        prop_assert!(matches!(step, Step::Done(answer) if answer == refused));
    }
}
