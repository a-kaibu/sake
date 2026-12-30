use proptest::prelude::*;
use sake_image::Palette;

use super::*;
use crate::object::Face;
use crate::source::Objects;
use crate::testing::{blank_word, holding};

const THIS: u32 = 0x1000;

fn placed() -> Objects {
    let mut objects = Objects::default();
    objects.insert(Face::Palette, THIS, Object::Palette(Palette::default()));
    objects
}

proptest! {
    #[test]
    fn the_count_is_checked_before_the_colors(source in 0_u32..2, count in 0_u32..400) {
        let (mut objects, mut memory) = (placed(), blank_word(0));
        let args = (ComObject(THIS), Va::new(source), DataLength(count), Bool32(0));
        let started = InitializeFromBitmap::start(holding(&mut objects, &mut memory), args);
        let asked = matches!(started, Ok(Step::Ask(Wanted::Guest { .. }, _)));
        prop_assert_eq!(asked, source != 0 && (2..=256).contains(&count));
    }
}
