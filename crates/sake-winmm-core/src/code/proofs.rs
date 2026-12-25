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
