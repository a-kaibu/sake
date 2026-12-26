//! コンソールの証明。

use super::{ConsolePages, REFUSED_PAGES, Side, usable};
use sake::run::CodePage;
use sake::win::kernel32::codepage::valid::measured_validity;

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
