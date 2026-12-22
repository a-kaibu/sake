//! 表示の装置の DC の Kani ハーネス。対象関数と入力範囲は docs/proofs.tsv。

use super::{Delete, Display, Named, Opened, Release, delete_answer, is_display_driver, opened, release_answer};
use crate::win::error::WinError;

/// guest/createdc.golden の段階の移り変わり: 作ったままの DC だけを ReleaseDC が残し DeleteDC が消す。ReleaseDC の後の
/// DeleteDC は断り、消した後の ReleaseDC は ERROR_DC_NOT_FOUND。CreateICA の DC は ReleaseDC が消す前から断る (guest/createic.golden)。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_display_transitions() {
    let display: Display = match kani::any::<u8>() % 4 {
        0 => Display::Live,
        1 => Display::Released,
        2 => Display::Information,
        _ => Display::Deleted,
    };
    let release = release_answer(display);
    let delete = delete_answer(display);
    assert_eq!(release == Release::Keep, display == Display::Live);
    assert_eq!(delete == Delete::Remove, matches!(display, Display::Live | Display::Information));
    assert_eq!(delete == Delete::Refuse, matches!(display, Display::Released | Display::Deleted));
    assert_eq!(release == Release::Fail(WinError::DC_NOT_FOUND), matches!(display, Display::Deleted | Display::Information));
}

/// 7 バイトの名前は ASCII の大文字と小文字を除いて "DISPLAY" と等しいときだけ表示の装置。
#[kani::proof]
#[kani::unwind(9)]
fn gdi_display_driver_name() {
    let name: [u8; 7] = kani::any();
    let expected = name.iter().zip(b"DISPLAY").all(|(byte, upper)| byte.to_ascii_uppercase() == *upper);
    assert_eq!(is_display_driver(&name), expected);
    assert!(!is_display_driver(b"SAKEDRV"));
}

/// DC を作る関数の答え: 任意の名前の組で、DC を作るのはドライバーが "DISPLAY" のときだけで、そのとき装置の名前によらない。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_display_opened() {
    let name = || match kani::any::<u8>() % 3 {
        0 => Named::Null,
        1 => Named::Display,
        _ => Named::Other,
    };
    let (driver, device) = (name(), name());
    let answer = opened(driver, device);
    assert_eq!(answer == Opened::Display, driver == Named::Display);
    assert_eq!(answer == Opened::Nothing, driver != Named::Display && device == Named::Null);
    assert_eq!(answer == Opened::NoPrinter, driver == Named::Null && device == Named::Display);
}
