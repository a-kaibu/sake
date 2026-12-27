//! 16 ビットのプログラムがシステムのクラスのコントロールに送る番号。

/// 16 ビットの `BM_GETCHECK` (`WM_USER`)。
const FIRST: u32 = 0x0400;
/// 16 ビットの `BM_SETSTYLE`。
const LAST: u32 = 0x0404;
/// 32 ビットの `BM_GETCHECK`。
const BUTTON: u32 = 0x00F0;

/// 16 ビットのプログラムがボタンに送る番号 `message` の、32 ビットの番号。
///
/// # 契約
/// - 後: BM_GETCHECK から BM_SETSTYLE の 16 ビットの番号は 32 ビットの番号、他はそのまま @test(wow::tests::buttons)
#[must_use]
pub const fn button_number(message: u32) -> u32 {
    if FIRST <= message && message <= LAST { BUTTON.saturating_add(message.saturating_sub(FIRST)) } else { message }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use super::*;

    proptest! {
        #[test]
        fn buttons(message in prop_oneof![any::<u32>(), FIRST..=LAST]) {
            let wide = button_number(message);
            if (FIRST..=LAST).contains(&message) {
                prop_assert_eq!(wide.checked_sub(BUTTON), message.checked_sub(FIRST));
            } else {
                prop_assert_eq!(wide, message);
            }
        }
    }
}
