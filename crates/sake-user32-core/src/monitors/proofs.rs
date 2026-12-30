//! GetMonitorInfo の構造体の大きさ。

use sake_kernel32_core::encoding::Encoding;

use super::{InfoForm, info_form};

/// 40 はどちらの文字種でも装置名なし、A 版の 72 と W 版の 104 だけが装置名つき、他は無効な引数。任意の大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn user_monitor_info_form() {
    let (wide, size): (bool, u32) = kani::any();
    let named = if wide { 104 } else { 72 };
    let expected = if size == 40 {
        Some(InfoForm::Plain)
    } else {
        (size == named).then_some(InfoForm::WithDevice)
    };
    assert!(info_form(if wide { Encoding::Wide } else { Encoding::Ansi }, size) == expected);
}
