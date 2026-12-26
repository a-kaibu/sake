//! 並べ方の順の、本体の口。キーと重みの決まりは [`sake_kernel32_core::sortkey`]。

use std::cmp::Ordering;

use sake_kernel32_core::sortkey::{Page, Pair, Rules, compare_keys};

use crate::run::CodePage;

/// 実行の設定のコードページの、並べ方の地域。
///
/// # 契約
/// - 後: 932 なら日本語、1252 なら西欧 @test(sake::guests sortkey::the_default_host_matches_windows)
pub(super) const fn page(code_page: CodePage) -> Page {
    match code_page {
        CodePage::Japanese => Page::Japanese,
        CodePage::Western => Page::Western,
    }
}

/// [`page`] の逆。
///
/// # 契約
/// - 後: 日本語なら 932、西欧なら 1252 @test(sake::guests cmpw::the_default_host_matches_windows)
pub(super) const fn code_page(page: Page) -> CodePage {
    match page {
        Page::Japanese => CodePage::Japanese,
        Page::Western => CodePage::Western,
    }
}

/// 大文字と小文字を区別しない並びの順 (lstrcmpiA と、user32 の一覧の CBS_SORT)。
///
/// # 契約
/// - 拒む: 並びの順を測っていないバイトがあれば `None`
/// - 後: 同じバイトなら等しい、他は [`compare_keys`] の順 @test(sake::guests dxmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[must_use]
pub fn text_order(first: &[u8], second: &[u8], code_page: CodePage) -> Option<Ordering> {
    if first == second {
        return Some(Ordering::Equal);
    }
    compare_keys(Pair { first, second }, Rules { ignore_case: true, string_sort: false, numbers: false, ignore_symbols: false, code_page: page(code_page) })
}
