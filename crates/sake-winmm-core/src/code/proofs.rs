//! MCI の失敗の番号の証明。

use super::Code;

/// 失敗の番号は MCIERR_* の範囲にあり、0 (成功) にならない。
#[kani::proof]
#[kani::unwind(1)]
fn mci_failure_codes() {
    let code: Code = kani::any();
    let word = code.word();
    assert!(word > 0x100 && word <= 0x148);
}

/// 文を引く番号はいつも 16 ビットに収まる。装置の番号の付いた番号は、下の 16 ビットに依らず同じ駆動の誤りになる。
#[kani::proof]
#[kani::unwind(1)]
fn mci_error_codes_stay_in_the_table() {
    let error: u32 = kani::any();
    let code = super::table_code(error);
    assert!(code <= 0xFFFF);
    assert_eq!(code, if error <= 0xFFFF { error } else { 0x116 });
}

/// 束は 16 個ずつ。
#[kani::proof]
#[kani::unwind(1)]
fn mci_bundles_hold_sixteen() {
    let (one, other): (u32, u32) = (kani::any(), kani::any());
    assert_eq!(super::Bundle::of(one) == super::Bundle::of(other), one / 16 == other / 16);
}
