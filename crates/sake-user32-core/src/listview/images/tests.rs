use proptest::prelude::*;

use super::{Given, Icon, Images, Set, Styled, destroyed, list_of, restyled, set_list, sized};
use crate::cases::User32Case;
use crate::listview::ex::{ExChange, Extended, row_for_icon};
use crate::listview::scroll::RowHeight;

proptest! {
    #[test]
    fn a_list_is_kept_and_the_old_answered(kind in 0u32..3, handle: u32, old: u32) {
        let mut images = Images { small: old, large: old, ..Images::default() };
        let got = set_list(&mut images, Given { kind, handle });
        match (kind, handle == 0) {
            (0, _) => prop_assert_eq!((got, list_of(images, 0)), (Ok(Set::Answer(old)), Ok(handle))),
            (1, true) => prop_assert_eq!((got, list_of(images, 1)), (Ok(Set::Answer(old)), Ok(0))),
            (1, false) => prop_assert_eq!((got, list_of(images, 1)), (Ok(Set::Measure { old }), Ok(old))),
            _ => prop_assert_eq!(got, Err(User32Case::ListItemForm)),
        }
        prop_assert_eq!(list_of(images, 2), Err(User32Case::ListItemForm));
    }

    #[test]
    fn a_shared_list_is_kept(small in 0u32..3, large in 0u32..3, shared: bool) {
        let got = destroyed(Images { small, large, icon: None, shared });
        let expected = match (shared, small, large) {
            (true, ..) | (false, 0, 0) => None,
            (false, 0, large) => Some((large, 0)),
            (false, small, large) => Some((small, large)),
        };
        prop_assert_eq!(got, expected);
    }

    #[test]
    fn a_sized_icon_sets_the_row(handle: u32, width in 0u32..100, height in 0u32..100) {
        let mut images = Images::default();
        let line = sized(&mut images, handle, Icon { width, height }, RowHeight::DEFAULT);
        prop_assert_eq!(line, row_for_icon(height, RowHeight::DEFAULT));
        prop_assert_eq!((images.small, super::width(images)), (handle, width));
    }

    #[test]
    fn a_style_needs_its_measured_font(value in 0u32..64, own_font: bool, headless: bool) {
        let change = ExChange { mask: 0, value };
        let got = restyled(Styled { old: Extended::default(), own_font, headless }, change);
        let new = change.applied(Extended::default());
        prop_assert_eq!(got.is_ok(), new.measured() && own_font == headless);
        if let Ok((style, _)) = got {
            prop_assert_eq!(style, new);
        }
    }
}
