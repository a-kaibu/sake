use proptest::prelude::*;
use sake_image::Format;
use sake_winapi::step::Answer;

use super::*;
use crate::object::Face;
use crate::source::Objects;
use crate::testing::{blank_word, holding as lent, word};

const FACTORY: u32 = 0x10;
const UNDER: u32 = 0x20;
const OUT: u32 = 0x4000;
const WHOLE: Size = Size { width: 4, height: 3 };

fn placed() -> Objects {
    let mut objects = Objects::default();
    objects.insert(Face::Factory, FACTORY, Object::Factory);
    let bitmap = Bitmap { size: WHOLE, format: Format::Bgra32, resolution: [7; 4], palette: None, locks: Locks::Free, pixels: Pixels::Pending(0x99) };
    objects.insert(Face::Bitmap, 0x99, Object::Bitmap(Bitmap { pixels: Pixels::Held(crate::bitmap::Held { at: 4, stride: 16 }), ..bitmap.clone() }));
    objects.insert(Face::Bitmap, UNDER, Object::Bitmap(bitmap));
    objects
}

fn value(step: &Stepped) -> Option<u32> {
    match step {
        Ok(Step::Done(Answer { value, .. })) => Some(*value),
        _ => None,
    }
}

proptest! {
    #[test]
    fn a_source_becomes_a_bitmap_by_the_option(option in 0_u32..5) {
        let (mut objects, mut memory) = (placed(), blank_word(OUT));
        let args = (ComObject(FACTORY), ComObject(UNDER), EnumNumber(option), sake_winapi::portable::WordOut::narrow(Va::new(OUT)));
        let started = CreateBitmapFromSource::start(lent(&mut objects, &mut memory), args);
        match option {
            0 => {
                prop_assert_eq!(value(&started), Some(0));
                prop_assert_eq!(word(&memory, OUT), UNDER);
            }
            1 => {
                let pending = match started {
                    Ok(Step::Ask(Wanted::Object(object), _)) => matches!(*object, Object::Bitmap(Bitmap { pixels: Pixels::Pending(UNDER), .. })),
                    _ => false,
                };
                prop_assert!(pending);
            }
            2 => {
                let rect = match started {
                    Ok(Step::Ask(Wanted::Copy { rect, .. }, _)) => Some(rect),
                    _ => None,
                };
                prop_assert_eq!(rect, Some(Rect { x: 0, y: 0, size: WHOLE }));
            }
            _ => prop_assert_eq!(value(&started), Some(crate::refusal::code(Refusal::InvalidArgument))),
        }
    }

    #[test]
    fn a_rectangle_is_cut_to_the_source(x in 0_u32..4, y in 0_u32..3, width in 1_u32..8, height in 1_u32..8) {
        let (mut objects, mut memory) = (placed(), blank_word(OUT));
        let args = (ComObject(FACTORY), ComObject(UNDER), Pixel(x), Pixel(y), Span(width), Span(height), sake_winapi::portable::WordOut::narrow(Va::new(OUT)));
        let started = CreateBitmapFromSourceRect::start(lent(&mut objects, &mut memory), args);
        let rect = match started {
            Ok(Step::Ask(Wanted::Copy { rect, .. }, _)) => Some(rect),
            _ => None,
        };
        let size = Size { width: width.min(WHOLE.width.wrapping_sub(x)), height: height.min(WHOLE.height.wrapping_sub(y)) };
        prop_assert_eq!(rect, Some(Rect { x, y, size }));
    }

    #[test]
    fn a_decoder_is_asked_for_after_the_checks(stream in 0_u32..2, cache in 0_u32..3) {
        let (mut objects, mut memory) = (placed(), blank_word(OUT));
        let args = (ComObject(FACTORY), ComObject(stream), Va::new(0), EnumNumber(cache), sake_winapi::portable::WordOut::narrow(Va::new(OUT)));
        let started = CreateDecoderFromStream::start(lent(&mut objects, &mut memory), args);
        if stream == 0 {
            prop_assert_eq!(value(&started), Some(crate::refusal::code(Refusal::InvalidArgument)));
        } else {
            let loads = match started {
                Ok(Step::Ask(Wanted::Stream { on_load, .. }, _)) => Some(on_load),
                _ => None,
            };
            prop_assert_eq!(loads, Some(cache == 1));
        }
        let args = (ComObject(FACTORY), Va::new(stream), Va::new(0), AccessMask(0), EnumNumber(cache), sake_winapi::portable::WordOut::narrow(Va::new(OUT)));
        let opened = CreateDecoderFromFilename::start(lent(&mut objects, &mut memory), args);
        prop_assert_eq!(matches!(opened, Ok(Step::Ask(Wanted::Open { .. }, _))), stream != 0);
    }
}
