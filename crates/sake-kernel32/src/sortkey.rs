//! 並べ方の順の、本体の口。キーと重みの決まりは [`sake_kernel32_core::sortkey`]。

use std::cmp::Ordering;

use sake_kernel32_core::compare::page;
use sake_kernel32_core::sortkey::{Pair, Rules, compare_keys};

use sake::run::CodePage;

/// 大文字と小文字を区別しない並びの順 (lstrcmpiA と、user32 の一覧の CBS_SORT)。
///
/// # 契約
/// - 拒む: 並びの順を測っていないバイトがあれば `None`
/// - 後: 同じバイトなら等しい、他は [`compare_keys`] の順 @test(sake::guests dxmenu::the_default_host_matches_windows)
#[must_use]
pub fn text_order(first: &[u8], second: &[u8], code_page: CodePage) -> Option<Ordering> {
    if first == second {
        return Some(Ordering::Equal);
    }
    compare_keys(Pair { first, second }, Rules { ignore_case: true, string_sort: false, numbers: false, ignore_symbols: false, code_page: page(code_page) })
}
