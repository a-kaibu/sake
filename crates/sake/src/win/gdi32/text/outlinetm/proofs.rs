//! GetOutlineTextMetricsA の純な関数の証明。

use super::{FIXED_LEN, Fit, fit, language, scaled};
use crate::run::CodePage;

/// 任意の符号付き 16 ビットの値と 8 ビットの大きさで、TrueType の em の単位 (0・256・1000・1024・2048) の各々について
/// [`scaled`] が (値 × 大きさ) / em に最も近い画素 (半分は 0 から遠い方) で、0 の em は断ること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_outline_scaled() {
    const UNITS_PER_EM: [u16; 5] = [0, 256, 1000, 1024, 2048];
    let units: i16 = kani::any();
    let ppem: u8 = kani::any();
    let which: usize = kani::any();
    kani::assume(which < UNITS_PER_EM.len());
    let upm = UNITS_PER_EM[which];
    let got = scaled(i32::from(units), u32::from(ppem), upm);
    if upm == 0 {
        assert_eq!(got, None);
    } else {
        let value = i64::from(got.unwrap());
        let upm = i64::from(upm);
        let exact = i64::from(units) * i64::from(ppem) * 2;
        let apart = (2 * value * upm - exact) * i64::from(units.signum());
        assert!(-upm < apart && apart <= upm);
    }
}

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
