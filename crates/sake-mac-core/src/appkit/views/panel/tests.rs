use proptest::prelude::*;

use super::{Rgb, Typed};
use crate::appkit::views::{Kind, PanelParts, Pressed, Screen};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn value(screen: &Screen, at: u64) -> Vec<u16> {
    match screen.views.get(&at).map(|view| &view.kind) {
        Some(Kind::Field { value, .. }) => value.clone(),
        other => panic!("{other:?}"),
    }
}

proptest! {
    #[test]
    fn a_colour_reads_back_from_its_hex(red in any::<u8>(), green in any::<u8>(), blue in any::<u8>()) {
        let colour = Rgb { red, green, blue };
        prop_assert_eq!(Typed::of(&colour.hex()), Typed::Picked(colour));
        let parts = PanelParts { window: 1, content: 2, channels: [[3, 4], [5, 6], [7, 8]], caption: 9, hex: 10 };
        let mut screen = Screen::default();
        screen.open_panel(parts, 11);
        prop_assert!(screen.is_panel(1));
        prop_assert_eq!(screen.main_content(), None);
        let serial = screen.views.get(&10).unwrap().serial;
        prop_assert_eq!(screen.put(serial, &colour.hex()), Ok(Pressed::Picked(colour)));
        prop_assert_eq!([value(&screen, 4), value(&screen, 6), value(&screen, 8)], [units(&red.to_string()), units(&green.to_string()), units(&blue.to_string())]);
        // (16 進の字の無い文字は、欄を今の色に戻す)
        prop_assert_eq!(screen.put(serial, &units("zz")), Ok(Pressed::Nothing));
        prop_assert_eq!(value(&screen, 10), colour.hex());
        screen.take_color(12);
        prop_assert_eq!(screen.panel.map(|panel| panel.color), Some(12));
        screen.paint(Rgb::WHITE);
        prop_assert_eq!(value(&screen, 10), units("FFFFFF"));
    }

    #[test]
    fn other_shapes_are_not_taken(text in "[0-9a-f]{1,5}|[0-9a-f]{7,9}") {
        prop_assert_eq!(Typed::of(&units(&text)), Typed::Unmeasured);
    }
}
