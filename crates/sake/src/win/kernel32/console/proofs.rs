//! コンソールの証明。

use super::{ConsolePages, REFUSED_PAGES, Side, usable};
use crate::run::CodePage;
use crate::win::kernel32::codepage::valid::measured_validity;

/// 新しいコンソールの両側は地域の設定の OEM コードページで、一方を変えても他方は変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn console_pages() {
    let (region, oem) = if kani::any() { (CodePage::Japanese, 932) } else { (CodePage::Western, 437) };
    let mut pages = ConsolePages::new(region);
    assert_eq!((pages.page(Side::Input), pages.page(Side::Output)), (oem, oem));
    let (input, output): (u32, u32) = (kani::any(), kani::any());
    pages.set(Side::Input, input);
    assert_eq!((pages.page(Side::Input), pages.page(Side::Output)), (input, oem));
    pages.set(Side::Output, output);
    assert_eq!((pages.page(Side::Input), pages.page(Side::Output)), (input, output));
}

/// 使えないと測った番号は使えず `IsValidCodePage` の表と重ならない。他の番号は `IsValidCodePage` と同じ答え。
#[kani::proof]
#[kani::unwind(40)]
fn console_page_validity() {
    let page: u32 = kani::any();
    if REFUSED_PAGES.contains(&page) {
        assert_eq!(usable(page), Some(false));
        assert_eq!(measured_validity(page), None);
    } else {
        assert_eq!(usable(page), measured_validity(page));
    }
}
