use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::testing::{decoding, holding, word};

const THIS: u32 = 0x1000;
const FRAME: u32 = 0x2000;
const OUT: u32 = 0x4000;

fn placed() -> Objects {
    let mut objects = Objects::default();
    objects.insert(Face::Decoder, THIS, Object::Decoder(Box::new(decoding())));
    objects
}

fn memory() -> BTreeMap<u32, u8> {
    (OUT..OUT.wrapping_add(4)).map(|at| (at, 0xcc)).collect()
}

fn value(step: Stepped) -> Option<u32> {
    match step {
        Ok(Step::Done(answer)) => Some(answer.value),
        _ => None,
    }
}

proptest! {
    #[test]
    fn the_frames_are_counted_after_the_stream_is_read(null in any::<bool>()) {
        let (mut objects, mut memory) = (placed(), memory());
        let out = if null { 0 } else { OUT };
        let started = GetFrameCount::start(holding(&mut objects, &mut memory), (ComObject(THIS), Va::new(out)));
        if null {
            prop_assert_eq!(value(started), Some(code(Refusal::InvalidArgument)));
        } else {
            let Ok(Step::Ask(wanted, next)) = started else { panic!("読み進める頼みが無い") };
            prop_assert_eq!(wanted, Wanted::Scan { this: THIS, upto: u32::MAX, counts: true });
            prop_assert_eq!(value(GetFrameCount::resume(holding(&mut objects, &mut memory), next, Supplied::Done)), Some(0));
            prop_assert_eq!(word(&memory, OUT), 1);
        }
    }

    #[test]
    fn a_frame_is_one_pointer_and_one_more_reference(number in 0_u32..3) {
        let (mut objects, mut memory) = (placed(), memory());
        let started = GetFrame::start(holding(&mut objects, &mut memory), (ComObject(THIS), Index(number), Va::new(OUT)));
        let Ok(Step::Ask(wanted, next)) = started else { panic!("読み進める頼みが無い") };
        prop_assert_eq!(wanted, Wanted::Scan { this: THIS, upto: number.wrapping_add(1), counts: false });
        let reached = GetFrame::resume(holding(&mut objects, &mut memory), next, Supplied::Done);
        if number == 0 {
            let Ok(Step::Ask(wanted, next)) = reached else { panic!("絵を作る頼みが無い") };
            prop_assert_eq!(wanted, Wanted::Shown { this: THIS, number });
            objects.add_face(ComObject(THIS), Face::Frame(number), FRAME);
            prop_assert_eq!(value(GetFrame::resume(holding(&mut objects, &mut memory), next, Supplied::Shown(FRAME))), Some(0));
            prop_assert_eq!(word(&memory, OUT), FRAME);
            prop_assert_eq!(objects.add_ref(THIS, foreign()).map_err(|_| ()), Ok(3));
        } else {
            prop_assert_eq!(value(reached), Some(code(Refusal::FrameMissing)));
            prop_assert_eq!(word(&memory, OUT), 0xcccc_cccc);
        }
    }
}
