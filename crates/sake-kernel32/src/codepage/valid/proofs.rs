//! IsValidCodePage の Kani ハーネス。

use sake::win::args::Flags;
use sake::win::args::LocaleNumber;
use crate::codepage::valid::MEASURED;
use crate::codepage::valid::MEASURED_LOCALES;
use crate::codepage::valid::measured_locale_validity;
use crate::codepage::valid::measured_validity;

/// 表は番号の小さい順で重ならず、測った番号はその答えを、測っていない番号は `None` を返す。
#[kani::proof]
#[kani::unwind(40)]
fn valid_code_page_table() {
    let page: u32 = kani::any();
    let found = MEASURED.iter().position(|(measured, _)| *measured == page);
    match found {
        Some(index) => assert_eq!(measured_validity(page), MEASURED.get(index).map(|(_, valid)| *valid)),
        None => assert_eq!(measured_validity(page), None),
    }
    assert!(MEASURED.windows(2).all(|pair| matches!(pair, [(a, _), (b, _)] if a < b)));
    assert_eq!(measured_validity(932), Some(true));
    assert_eq!(measured_validity(0), Some(false));
}

/// 旗 3 は測った LCID の全てで偽、旗 0・1・2 は表の答え、他の旗と測っていない LCID は `None`。
#[kani::proof]
#[kani::unwind(16)]
fn valid_locale_table() {
    let locale: u32 = kani::any();
    let flags: u32 = kani::any();
    let found = MEASURED_LOCALES.iter().find(|(measured, _)| *measured == locale).map(|(_, valid)| *valid);
    let expected = match (found, flags) {
        (Some(valid), 0..=2) => Some(valid),
        (Some(_), 3) => Some(false),
        _ => None,
    };
    assert_eq!(measured_locale_validity(LocaleNumber(locale), Flags(flags)), expected);
    assert!(MEASURED_LOCALES.windows(2).all(|pair| matches!(pair, [(a, _), (b, _)] if a < b)));
    assert_eq!(measured_locale_validity(LocaleNumber(0x411), Flags(1)), Some(true));
}
