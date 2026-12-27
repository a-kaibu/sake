//! コンソールのコードページの証明。

use super::{ConsolePages, Side};

/// 新しいコンソールの両側は地域の設定の OEM コードページで、一方を変えても他方は変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn console_pages() {
    let oem: u32 = kani::any();
    let mut pages = ConsolePages::new(oem);
    assert_eq!((pages.page(Side::Input), pages.page(Side::Output)), (oem, oem));
    let (input, output): (u32, u32) = (kani::any(), kani::any());
    pages.set(Side::Input, input);
    assert_eq!((pages.page(Side::Input), pages.page(Side::Output)), (input, oem));
    pages.set(Side::Output, output);
    assert_eq!((pages.page(Side::Input), pages.page(Side::Output)), (input, output));
}
