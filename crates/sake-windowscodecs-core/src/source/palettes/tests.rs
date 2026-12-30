use proptest::prelude::*;
use sake_image::{Format, Predefined, Rect, Size};
use sake_ordered::BTreeMap;

use super::*;
use crate::bitmap::{Bitmap, Held};
use crate::foreign::Lazy;
use crate::lock::Locks;
use crate::object::Face;
use crate::testing::guest;
use crate::turning::Clipper;

const THIS: u32 = 0x10;
const UNDER: u32 = 0x20;
const OUT: u32 = 0x30;
const SOURCE: u32 = 0x40;

fn palette(transparent: bool) -> Palette {
    Palette::predefined(Predefined::BlackWhite, transparent)
}

/// 切り抜き `THIS` の下のビットマップ `UNDER` と、空のパレット `OUT`。
fn placed(pixels: Pixels, held: Option<Palette>) -> Objects {
    let size = Size { width: 1, height: 1 };
    let mut objects = Objects::default();
    objects.insert(Face::Clipper, THIS, Object::Clipper(Some(Clipper { source: UNDER, rect: Rect { x: 0, y: 0, size } })));
    objects.insert(Face::Bitmap, UNDER, Object::Bitmap(Bitmap { size, format: Format::Bgra32, resolution: [0; 4], palette: held, locks: Locks::Free, pixels }));
    objects.insert(Face::Palette, OUT, Object::Palette(Palette::default()));
    objects
}

fn written(objects: &Objects) -> Palette {
    let Some(Object::Palette(palette)) = objects.kind_ref(OUT) else { panic!("パレットが無い") };
    palette.clone()
}

proptest! {
    #[test]
    fn wrappers_show_their_sources_palette(transparent in any::<bool>(), held in any::<bool>(), pending in any::<bool>()) {
        let pixels = if pending { Pixels::Pending(SOURCE) } else { Pixels::Held(Held { at: 4, stride: 4 }) };
        let mut objects = placed(pixels, held.then(|| palette(transparent)));
        let mut memory = BTreeMap::new();
        let started = CopyPalette::start(State { objects: &mut objects, guest: guest(&mut memory) }, (ComObject(THIS), Va::new(OUT)));
        if pending {
            let asked = match started {
                Ok(Step::Ask(Wanted::Load { this }, _)) => Some(this),
                _ => None,
            };
            prop_assert_eq!(asked, Some(UNDER));
        } else {
            let value = match started {
                Ok(Step::Done(answer)) => Some(answer.value),
                _ => None,
            };
            let expected = if held { 0 } else { code(Refusal::PaletteUnavailable) };
            prop_assert_eq!(value, Some(expected));
            prop_assert_eq!(written(&objects), if held { palette(transparent) } else { Palette::default() });
        }
    }

    #[test]
    fn an_unfilled_bitmap_asks_for_its_source(out in any::<u32>()) {
        let mut objects = Objects::default();
        objects.insert(Face::Bitmap, THIS, Object::GuestBitmap(Lazy { source: SOURCE }));
        let mut memory = BTreeMap::new();
        let started = CopyPalette::start(State { objects: &mut objects, guest: guest(&mut memory) }, (ComObject(THIS), Va::new(out)));
        let asked = match started {
            Ok(Step::Ask(wanted, _)) => Some(wanted),
            _ => None,
        };
        prop_assert_eq!(asked, Some(Wanted::Fill { this: THIS, source: SOURCE, out }));
    }
}
