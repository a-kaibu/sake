//! GetOutlineTextMetricsA の純な関数の証明。

use super::layout::language;
use super::{FIXED_LEN, Fit, fit};
use sake_kernel32_core::codepage::CodePage;

/// 既定のコードページの言語が、932 は 0x411、1252 は 0x409 であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_outline_language() {
    assert_eq!(language(CodePage::Japanese), 0x411);
    assert_eq!(language(CodePage::Western), 0x409);
}

/// 任意の大きさで、書く大きさが出力先に収まり、全体が入るときだけ全体を書き、構造体が入って文字列が入らないときだけ断ること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_outline_fits() {
    let total: usize = kani::any();
    let room: usize = kani::any();
    kani::assume(total > FIXED_LEN);
    match fit(total, room) {
        Fit::Whole => assert!(room >= total),
        Fit::Sliver(len) => assert!(len == room && len < 4),
        Fit::Head(len) => assert!(len == room && len >= 4 && len <= FIXED_LEN),
        Fit::Short => assert!(room > FIXED_LEN && room < total),
    }
}
