use proptest::prelude::*;
use sake_image::{Format, Size};

use super::*;
use crate::bitmap::{Bitmap, Held, Pixels};
use crate::lock::Locks;
use crate::object::{Face, Object};
use crate::refusal::{Refusal, code};
use crate::source::Objects;
use crate::testing::{blank_word, holding};

const THIS: u32 = 0x1000;
const OUT: u32 = 0x4000;
const WHOLE: Size = Size { width: 4, height: 3 };

fn placed() -> Objects {
    let mut objects = Objects::default();
    let bitmap = Bitmap { size: WHOLE, format: Format::Bgra32, resolution: [0; 4], palette: None, locks: Locks::Free, pixels: Pixels::Held(Held { at: 8, stride: 16 }) };
    objects.insert(Face::Bitmap, THIS, Object::Bitmap(bitmap));
    objects
}

proptest! {
    #[test]
    fn the_rectangle_is_checked_before_copying(stride in 0_u32..32, size in 0_u32..64, out in prop_oneof![Just(0_u32), Just(OUT)]) {
        let (mut objects, mut memory) = (placed(), blank_word(OUT));
        let args = (ComObject(THIS), Va::new(0), DataLength(stride), DataLength(size), Va::new(out));
        let Ok(Step::Ask(Wanted::Elsewhere(call), next)) = CopyPixels::start(holding(&mut objects, &mut memory), args) else { panic!("先に殻に聞かない") };
        prop_assert_eq!(call.this, THIS);
        let resumed = CopyPixels::resume(holding(&mut objects, &mut memory), next, Supplied::Own);
        let answer = match resumed {
            Ok(Step::Done(answer)) => Some(answer.value),
            _ => None,
        };
        let copied = matches!(resumed, Ok(Step::Ask(Wanted::Copy { format: Format::Bgra32, .. }, _)));
        if out == 0 {
            prop_assert_eq!(answer, Some(code(Refusal::InvalidArgument)));
        } else if stride < 16 {
            prop_assert_eq!(answer, Some(code(Refusal::InvalidArgument)));
        } else if size < stride.saturating_mul(2).saturating_add(16) {
            prop_assert_eq!(answer, Some(code(Refusal::InsufficientBuffer)));
        } else {
            prop_assert!(copied);
        }
    }
}
