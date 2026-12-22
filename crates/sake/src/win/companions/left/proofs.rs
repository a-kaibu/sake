//! 読み込んだ後の最後のエラーの証明。

use super::{Left, Witness, answer};
use crate::win::WinError;

/// 書く値は決まり方と答えを分ける DLL だけで決まり、要る DLL の有無が分からないときだけ拒む。
#[kani::proof]
#[kani::unwind(1)]
fn load_errors_left() {
    let left: Left = kani::any();
    let (registry, windows, input, other): (Option<bool>, Option<bool>, Option<bool>, Option<bool>) = kani::any();
    let loaded = |witness| match witness {
        Witness::Advapi32 => registry,
        Witness::User32 => windows,
        Witness::Dinput | Witness::Dinput8 => input,
        Witness::Combase | Witness::Dxgi | Witness::Oleaut32 | Witness::Ucrtbase | Witness::Winmm => other,
    };
    let found = answer(left, loaded);
    match left {
        Left::Kept => assert_eq!(found, Ok(None)),
        Left::Always(error) => assert_eq!(found, Ok(Some(error))),
        Left::Without(witness, absent, present) => match loaded(witness) {
            None => assert!(found.is_err()),
            Some(true) => assert_eq!(found, Ok(present)),
            Some(false) => assert_eq!(found, Ok(Some(absent))),
        },
        Left::Shell => {
            assert_eq!(found.is_err(), registry.is_none() || windows.is_none());
            assert_eq!(found == Ok(None), registry == Some(true) && windows == Some(true));
            assert_eq!(found == Ok(Some(WinError::SXS_KEY_NOT_FOUND)), registry == Some(true) && windows == Some(false));
        }
        Left::Gdiplus => {
            assert_eq!(found.is_err(), windows.is_none() || other.is_none() || (other == Some(false) && input.is_none()));
            assert_eq!(found == Ok(None), windows == Some(true) && (other == Some(true) || (other == Some(false) && input == Some(true))));
            assert_eq!(found == Ok(Some(WinError::FILE_NOT_FOUND)), windows == Some(true) && other == Some(false) && input == Some(false));
        }
        Left::Unmeasured => assert!(found.is_err()),
    }
}
