use proptest::prelude::*;
use sake_image::{Format, Size};

use super::*;
use crate::bitmap::{Bitmap, Held, Pixels};
use crate::lock::Locks;
use crate::object::Face;
use crate::source::Objects;
use crate::testing::{blank_word, holding, word};

const THIS: u32 = 0x1000;
const UNDER: u32 = 0x2000;
const OUT: u32 = 0x4000;

fn placed() -> Objects {
    let mut objects = Objects::default();
    objects.insert(Face::Converter, THIS, Object::Converter(Converter::New));
    let bitmap = Bitmap { size: Size { width: 1, height: 1 }, format: Format::Bgra32, resolution: [0; 4], palette: None, locks: Locks::Free, pixels: Pixels::Held(Held { at: 8, stride: 4 }) };
    objects.insert(Face::Bitmap, UNDER, Object::Bitmap(bitmap));
    objects
}

fn value(step: &Stepped) -> Option<u32> {
    match step {
        Ok(Step::Done(answer)) => Some(answer.value),
        _ => None,
    }
}

proptest! {
    #[test]
    fn a_refused_preparation_breaks_the_converter(refused in 1_u32..) {
        let (mut objects, mut memory) = (placed(), blank_word(OUT));
        let args = (ComObject(THIS), ComObject(UNDER), Va::new(8), EnumNumber(0), EnumNumber(0), sake_winapi::portable::DoubleBits(0), ValueType(0));
        let Ok(Step::Ask(Wanted::Prepare { under, .. }, next)) = Initialize::start(holding(&mut objects, &mut memory), args) else { panic!("用意を頼まない") };
        prop_assert_eq!(under, UNDER);
        let resumed = Initialize::resume(holding(&mut objects, &mut memory), next, Supplied::Prepared(Err(refused)));
        prop_assert_eq!(value(&resumed), Some(refused));
        let broken = matches!(objects.kind_ref(THIS), Some(Object::Converter(Converter::Broken(UNDER))));
        prop_assert!(broken);
    }

    #[test]
    fn a_failed_conversion_drops_its_converter(refused in 1_u32.., null in any::<bool>()) {
        let (mut objects, mut memory) = (placed(), blank_word(OUT));
        let under = if null { 0 } else { UNDER };
        let args = (Va::new(8), ComObject(under), sake_winapi::portable::WordOut::narrow(Va::new(OUT)));
        let Ok(Step::Ask(Wanted::Greet, next)) = ConvertBitmapSource::start(holding(&mut objects, &mut memory), args) else { panic!("最後のエラーを扱わない") };
        let greeted = ConvertBitmapSource::resume(holding(&mut objects, &mut memory), next, Supplied::Done);
        if null {
            prop_assert_eq!(value(&greeted), Some(crate::refusal::code(Refusal::InvalidArgument)));
        } else {
            let Ok(Step::Ask(Wanted::Object(_), next)) = greeted else { panic!("変換器を作らない") };
            let made = ConvertBitmapSource::resume(holding(&mut objects, &mut memory), next, Supplied::Made(THIS));
            let Ok(Step::Ask(Wanted::Prepare { .. }, next)) = made else { panic!("用意を頼まない") };
            let prepared = ConvertBitmapSource::resume(holding(&mut objects, &mut memory), next, Supplied::Prepared(Err(refused)));
            let Ok(Step::Ask(Wanted::Drop(THIS), next)) = prepared else { panic!("変換器を消さない") };
            let dropped = ConvertBitmapSource::resume(holding(&mut objects, &mut memory), next, Supplied::Done);
            prop_assert_eq!(value(&dropped), Some(refused));
            prop_assert_eq!(word(&memory, OUT), 0xcccc_cccc);
        }
    }
}
