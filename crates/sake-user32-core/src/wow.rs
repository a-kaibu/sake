//! 16 ビットのプログラムがシステムのクラスのコントロールに送る番号。

/// 16 ビットの `BM_GETCHECK` (`WM_USER`)。
const FIRST: u32 = 0x0400;
/// 16 ビットの `BM_SETSTYLE`。
const LAST: u32 = 0x0404;
/// 32 ビットの `BM_GETCHECK`。
const BUTTON: u32 = 0x00F0;

/// 16 ビットの `STM_SETICON` (`WM_USER`)。
const SET_ICON: u32 = 0x0400;
/// 16 ビットの `STM_GETICON`。
const GET_ICON: u32 = 0x0401;

/// 16 ビットのプログラムがアイコンの Static に送る番号 `message` の、32 ビットの番号。
///
/// # 契約
/// - 後: STM_SETICON と STM_GETICON の 16 ビットの番号は 32 ビットの番号 (0x170、0x171)、他はそのまま @test(wow::tests::icons)
#[must_use]
pub const fn icon_number(message: u32) -> u32 {
    match message {
        SET_ICON => 0x0170,
        GET_ICON => 0x0171,
        _ => message,
    }
}

/// 16 ビットのプログラムがボタンに送る番号 `message` の、32 ビットの番号。
///
/// # 契約
/// - 後: BM_GETCHECK から BM_SETSTYLE の 16 ビットの番号は 32 ビットの番号、他はそのまま @test(wow::tests::buttons)
#[must_use]
pub const fn button_number(message: u32) -> u32 {
    if FIRST <= message && message <= LAST { BUTTON.saturating_add(message.saturating_sub(FIRST)) } else { message }
}

/// 16 ビットの一覧のメッセージの最初の番号 (`WM_USER` + 1 が LB_ADDSTRING)。
const LIST_FIRST: u32 = 0x0401;
/// 16 ビットの一覧のメッセージの最後の番号 (LB_GETITEMHEIGHT)。
const LIST_LAST: u32 = 0x0422;
/// 32 ビットの LB_ADDSTRING。
const LIST_ADD: u32 = 0x0180;

/// 16 ビットのプログラムが一覧に送る番号 `message` の、32 ビットの番号。
///
/// # 契約
/// - 後: LB_ADDSTRING から LB_GETITEMHEIGHT の 16 ビットの番号は 32 ビットの番号、他はそのまま @test(wow::tests::lists)
#[must_use]
pub const fn list_number(message: u32) -> u32 {
    if LIST_FIRST <= message && message <= LIST_LAST { LIST_ADD.saturating_add(message.saturating_sub(LIST_FIRST)) } else { message }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use super::*;

    proptest! {
        #[test]
        fn icons(message in prop_oneof![any::<u32>(), SET_ICON..=GET_ICON]) {
            let expected = match message {
                0x0400 => 0x0170,
                0x0401 => 0x0171,
                other => other,
            };
            prop_assert_eq!(icon_number(message), expected);
        }

        #[test]
        fn lists(message in prop_oneof![any::<u32>(), LIST_FIRST..=LIST_LAST]) {
            let wide = list_number(message);
            if (LIST_FIRST..=LIST_LAST).contains(&message) {
                prop_assert_eq!(wide.checked_sub(LIST_ADD), message.checked_sub(LIST_FIRST));
            } else {
                prop_assert_eq!(wide, message);
            }
        }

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
