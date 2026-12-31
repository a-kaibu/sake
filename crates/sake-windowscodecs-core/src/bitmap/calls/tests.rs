use proptest::prelude::*;
use sake_image::{Format, Predefined, Size};

use super::*;
use crate::bitmap::Held;
use crate::foreign::Lazy;
use crate::lock::Locks;
use crate::object::Face;

const THIS: u32 = 0x10;
const PALETTE: u32 = 0x20;
const SOURCE: u32 = 0x30;

fn bitmap(pixels: Pixels) -> Object {
    Object::Bitmap(Bitmap { size: Size { width: 1, height: 1 }, format: Format::Bgra32, resolution: [0; 4], palette: None, locks: Locks::Free, pixels })
}

fn placed(object: Object) -> Objects {
    let mut objects = Objects::default();
    objects.insert(Face::Bitmap, THIS, object);
    objects.insert(Face::Palette, PALETTE, Object::Palette(Palette::predefined(Predefined::BlackWhite, false)));
    objects
}

/// ビットマップの持つパレットと解像度。
fn held(objects: &Objects) -> (Option<Palette>, [u32; 4]) {
    let Some(Object::Bitmap(bitmap)) = objects.kind_ref(THIS) else { panic!("ビットマップが無い") };
    (bitmap.palette.clone(), bitmap.resolution)
}

/// 下の語と上の語を並べた二つの解像度。
fn doubles([a, b, c, d]: [u32; 4]) -> [DoubleBits; 2] {
    [(a, b), (c, d)].map(|(low, high)| DoubleBits(u64::from(high) << 32 | u64::from(low)))
}

proptest! {
    #[test]
    fn a_change_lands_in_the_bitmap(words in any::<[u32; 4]>(), pending in any::<bool>(), palette in any::<bool>()) {
        let pixels = if pending { Pixels::Pending(SOURCE) } else { Pixels::Held(Held { at: 4, stride: 4 }) };
        let mut objects = placed(bitmap(pixels));
        let change = if palette { Change::Palette(PALETTE) } else { Change::Resolution(words) };
        let started = if palette {
            SetPalette::start(State { objects: &mut objects }, (ComObject(THIS), ComObject(PALETTE)))
        } else {
            let [x, y] = doubles(words);
            SetResolution::start(State { objects: &mut objects }, (ComObject(THIS), x, y))
        };
        let done = match started {
            Ok(Step::Ask(Wanted::Load { this }, next)) => {
                prop_assert!(pending);
                prop_assert_eq!(this, THIS);
                prop_assert_eq!(held(&objects), (None, [0; 4]));
                SetPalette::resume(State { objects: &mut objects }, next, ())
            }
            other => {
                prop_assert!(!pending);
                other
            }
        };
        let value = match done {
            Ok(Step::Done(answer)) => Some(answer.value),
            _ => None,
        };
        prop_assert_eq!(value, Some(0));
        let expected = match change {
            Change::Palette(_) => (Some(Palette::predefined(Predefined::BlackWhite, false)), [0; 4]),
            Change::Resolution(resolution) => (None, resolution),
        };
        prop_assert_eq!(held(&objects), expected);
    }

    #[test]
    fn an_unfilled_bitmap_asks_for_its_source(words in any::<[u32; 4]>()) {
        let mut objects = placed(Object::GuestBitmap(Lazy { source: SOURCE }));
        let [x, y] = doubles(words);
        let started = SetResolution::start(State { objects: &mut objects }, (ComObject(THIS), x, y));
        let asked = match started {
            Ok(Step::Ask(wanted, _)) => Some(wanted),
            _ => None,
        };
        prop_assert_eq!(asked, Some(Wanted::Fill { this: THIS, source: SOURCE, change: Change::Resolution(words) }));
    }

    #[test]
    fn a_missing_palette_changes_nothing(pending in any::<bool>()) {
        let pixels = if pending { Pixels::Pending(SOURCE) } else { Pixels::Held(Held { at: 4, stride: 4 }) };
        let mut objects = placed(bitmap(pixels));
        let started = SetPalette::start(State { objects: &mut objects }, (ComObject(THIS), ComObject(0)));
        let value = match started {
            Ok(Step::Done(answer)) => Some(answer.value),
            _ => None,
        };
        prop_assert_eq!(value, Some(0x8007_0057));
        prop_assert_eq!(held(&objects), (None, [0; 4]));
    }
}
