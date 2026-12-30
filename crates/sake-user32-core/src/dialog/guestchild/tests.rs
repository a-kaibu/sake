use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;

use super::{default_by_code, made, terminated};
use crate::cases::User32Case;
use crate::dialog::fake::{DIALOG, Fake, child};
use crate::template::Styles;

proptest! {
    #[test]
    fn a_child_keeps_its_bits(style in any::<u32>(), ex_style in any::<u32>()) {
        let out = made(Styles { style, ex_style });
        prop_assert_eq!((out.style, out.ex_style), (style | 0x4000_0000, ex_style | 4));
    }

    #[test]
    fn a_text_ends_with_its_terminator(text in "[a-z]{0,8}") {
        let units: Vec<u16> = text.encode_utf16().collect();
        let narrow = terminated(&units, false, CodePage::Western).map_err(|case| TestCaseError::fail(format!("{case:?}")))?;
        prop_assert_eq!(narrow, [text.as_bytes(), &[0]].concat());
        let wide = terminated(&units, true, CodePage::Western).map_err(|case| TestCaseError::fail(format!("{case:?}")))?;
        prop_assert_eq!(wide.len(), units.len().saturating_add(1).saturating_mul(2));
    }

    #[test]
    fn a_default_button_is_taken_once(code in any::<u32>()) {
        let mut fake = Fake::new(2);
        let first = default_by_code(&mut fake, DIALOG, child(1), code);
        prop_assert_eq!(first, Ok(()));
        let taken = code & 0x10 != 0;
        prop_assert_eq!((fake.modal.def_id, fake.modal.def_chosen), if taken { (1, true) } else { (0, false) });
        let second = default_by_code(&mut fake, DIALOG, child(0), code);
        prop_assert_eq!(second, if taken { Err(User32Case::UnmeasuredDialogStyle) } else { Ok(()) });
    }
}
