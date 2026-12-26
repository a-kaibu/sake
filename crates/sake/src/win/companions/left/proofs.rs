//! 読み込んだ後の最後のエラーの証明。

use super::{Left, Witness, answer, named_rule, rule};
use crate::win::api::Dll;
use crate::win::WinError;

/// 書く値は決まり方と答えを分ける DLL だけで決まり、要る DLL の有無が分からないときだけ拒む。
#[kani::proof]
#[kani::unwind(1)]
fn load_errors_left() {
    let left: Left = kani::any();
    let (registry, windows, input, ole, other): (Option<bool>, Option<bool>, Option<bool>, Option<bool>, Option<bool>) = kani::any();
    let loaded = |witness| match witness {
        Witness::Advapi32 => registry,
        Witness::User32 => windows,
        Witness::Dinput | Witness::Dinput8 => input,
        Witness::Ole32 | Witness::Shell32 => ole,
        Witness::Comctl32 => registry,
        Witness::Combase | Witness::Dxgi | Witness::Oleaut32 | Witness::Riched20 | Witness::Ucrtbase | Witness::Winmm => other,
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
        Left::Olepro => {
            assert_eq!(found.is_err(), other.is_none() || ole.is_none());
            assert_eq!(found == Ok(None), other == Some(true) && ole == Some(true));
            assert_eq!(found == Ok(Some(WinError::SUCCESS)), other == Some(true) && ole == Some(false));
        }
        Left::ComThenWindow => {
            let begun = other == Some(true) || (other == Some(false) && ole == Some(true));
            assert_eq!(found.is_err(), other.is_none() || (other == Some(false) && ole.is_none()) || windows.is_none());
            assert_eq!(found == Ok(None), begun && windows == Some(true));
            assert_eq!(found == Ok(Some(WinError::SXS_KEY_NOT_FOUND)), begun && windows == Some(false));
        }
        Left::Dialog => {
            assert_eq!(found.is_err(), registry.is_none() || other.is_none());
            assert_eq!(found == Ok(None), registry == Some(true) && other == Some(true));
            assert_eq!(found == Ok(Some(WinError::FILE_NOT_FOUND)), registry == Some(true) && other == Some(false));
        }
        Left::Unmeasured => assert!(found.is_err()),
    }
}

/// user32 を一緒に読み込む d3dx9_35 と d3dx9_43 は、user32 がまだのときだけ ERROR_SXS_KEY_NOT_FOUND を書き、有れば変えず、分からなければ拒む。
#[kani::proof]
#[kani::unwind(11)]
fn load_error_with_user32() {
    let user32: Option<bool> = kani::any();
    let others: Option<bool> = kani::any();
    let loaded = |witness| if witness == Witness::User32 { user32 } else { others };
    for left in [Some(rule(Dll::D3dx9)), named_rule("d3dx9_43")] {
        let Some(left) = left else { unreachable!() };
        match answer(left, loaded) {
            Ok(None) => assert_eq!(user32, Some(true)),
            Ok(Some(error)) => assert!(user32 == Some(false) && error == WinError::SXS_KEY_NOT_FOUND),
            Err(_) => assert!(user32.is_none()),
        }
    }
}
