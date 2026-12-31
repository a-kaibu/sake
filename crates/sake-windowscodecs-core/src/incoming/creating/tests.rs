use crate::refusal::Refusal;
use proptest::prelude::*;
use sake_winapi::invoke::Argument;
use sake_winapi::guest::Va;
use sake_winapi::step::Step;

use super::*;
use crate::testing::{guest, source_memory, SOURCE};

fn request(on_load: bool) -> Request {
    Request { stream: SOURCE, out: sake_winapi::portable::WordOut::narrow(Va::new(0x100)), on_load }
}

proptest! {
    #[test]
    fn the_first_call_asks_the_stream_for_an_interface(on_load in any::<bool>()) {
        let mut memory = source_memory();
        let mut sniffing = Sniffing::default();
        let step = start(State { sniffing: &mut sniffing, guest: guest(&mut memory), word: sake_winapi::word::Word::Narrow }, request(on_load));
        let Ok(Step::Ask(Wanted::Call(invoke), Next::Called(_))) = step else { return Err(TestCaseError::fail("始めの呼び出し")) };
        prop_assert_eq!(invoke.args.first(), Some(&Argument::Value(SOURCE)));
    }

    #[test]
    fn a_missing_block_is_out_of_memory(len in 1_u32..64, on_load in any::<bool>()) {
        let mut memory = source_memory();
        let mut sniffing = Sniffing::default();
        let making = Making { opening: Opening::new(Sniffing::default().sniffed().unwrap()).0, stream: SOURCE, out: sake_winapi::portable::WordOut::narrow(Va::new(0x100)), waiting: Waiting::Plain, on_load, walking: None, marking: None };
        let step = resume(State { sniffing: &mut sniffing, guest: guest(&mut memory), word: sake_winapi::word::Word::Narrow }, Next::Allocated(Box::new(making), len), Supplied::Block(None));
        let Ok(Step::Done(answer)) = step else { return Err(TestCaseError::fail("断り")) };
        prop_assert_eq!(answer.value, crate::refusal::code(Refusal::OutOfMemory));
    }
}
