use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hwnd;
use sake_winapi::step::{Answer, Step as Progress};

use super::walk::{arranged, next, place, send, stepped};
use super::*;

const BAR: Hwnd = Hwnd(1);
const PARENT: Hwnd = Hwnd(2);

fn seen(width: i32) -> Seen {
    Seen { style: 0x5680_0649, window: Rect { left: 0, top: 0, right: width, bottom: 4 }, parent: PARENT, id: 9 }
}

fn bars() -> BTreeMap<u32, Rebar> {
    let mut bars = BTreeMap::new();
    bars.insert(BAR.0, Rebar { bands: vec![Band { child: 3, style: 0x100, width: 50, wanted: 50, height: 22 }], ..Rebar::default() });
    bars
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    #[test]
    fn arranging_sends_each_notice_and_ends_with_the_answer(width in 100i32..2000, header in 1u32..1000, answer: u32) {
        let mut bars = bars();
        let mut step = arranged(&mut bars, BAR, (false, answer), Some(seen(width))).unwrap();
        let mut steps = 0_u32;
        while let Progress::Ask(request, continuation) = step {
            steps = u32::saturating_add(steps, 1);
            prop_assert!(steps < 40);
            step = match (request, continuation) {
                (Request::Seen(_), Next::Stepping(walk)) => stepped(&mut bars, walk, Some(seen(width))).unwrap(),
                (Request::Block(_), Next::Blocked(walk, band, parent, id)) => send(walk, band, (parent, id), header).unwrap(),
                (Request::Call(Function::Send, _), Next::Sent(walk, _, None)) | (Request::Call(Function::SetPos, _), Next::Stepped(walk)) => next(walk).unwrap(),
                (Request::Call(Function::Send, _), Next::Sent(walk, _, Some(index))) => place(&mut bars, walk, index, [0, 0, 10, 10]).unwrap(),
                _ => return Err(TestCaseError::fail("知らない問い")),
            };
        }
        prop_assert!(matches!(step, Progress::Done(done) if done == Answer::new(answer)));
    }
}
