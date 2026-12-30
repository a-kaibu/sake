use proptest::prelude::*;
use sake_winapi::args::Hwnd;
use sake_winapi::step::{Answer, Step};

use super::items::{addressed, after, deleting, send};
use super::sizing::{measured, seated, sized, widened};
use super::*;

const COMBO: Hwnd = Hwnd(1);
const PARENT: Hwnd = Hwnd(2);

fn combos() -> BTreeMap<u32, Held> {
    let mut combos = BTreeMap::new();
    combos.insert(COMBO.0, Held { combo: 3, edit: 4, ..Held::default() });
    combos
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    #[test]
    fn deleting_tells_every_item_from_the_last(count in 0usize..8, block in 1u32..1000) {
        let left = vec![Item::default(); count];
        let mut step = deleting(COMBO, left).unwrap();
        let mut told = 0_usize;
        while let Step::Ask(Request::Family(_), Next::Addressing(_, words, then)) = step {
            prop_assert_eq!(words[4], u32::try_from(count.saturating_sub(told).saturating_sub(1)).unwrap());
            told = told.saturating_add(1);
            let Step::Ask(Request::Block(_), Next::Blocked(parent, id, then)) = addressed(words, then, Some(Family { parent: PARENT, id: 9 })).unwrap() else { panic!() };
            let Step::Ask(Request::Call(..), Next::Sent(_, then)) = send(parent, id, then, block).unwrap() else { panic!() };
            step = after(then).unwrap();
        }
        prop_assert_eq!(told, count);
        prop_assert!(matches!(step, Step::Done(done) if done == Answer::new(1)));
    }

    #[test]
    fn a_wrong_height_is_set_and_a_right_one_is_laid_out(height in 0i32..100, width in 1u32..500) {
        let mut combos = combos();
        let window = Rect { left: 0, top: 0, right: 100, bottom: height };
        match measured(&mut combos, COMBO, Sizing::Created, Some(window)).unwrap() {
            Step::Ask(Request::Call(Function::SetPos, _), Next::Sized(hwnd, why)) => {
                let Step::Ask(Request::Width(_), _) = sized(hwnd, why).unwrap() else { panic!() };
            }
            Step::Ask(Request::Width(_), Next::Widening(hwnd, finish)) => {
                let Step::Ask(Request::Seat { .. }, Next::Seated(finish)) = widened(&mut combos, hwnd, finish, Some(width)).unwrap() else { panic!() };
                prop_assert!(matches!(seated(finish).unwrap(), Step::Done(_)));
            }
            Step::Done(_) | Step::Ask(..) => return Err(TestCaseError::fail("知らない問い")),
        }
    }
}
