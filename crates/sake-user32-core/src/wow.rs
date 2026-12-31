//! 16 ビットのプログラムがシステムのクラスのコントロールに送る番号。

use sake_geom::Rect;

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

/// 32 ビットの番号 `message` の一覧のメッセージの lParam が番地か (LB_ADDSTRING・LB_INSERTSTRING・LB_GETTEXT・LB_GETITEMRECT)。
///
/// # 契約
/// - 後: その四つだけ真 @test(wow::tests::list_pointers)
#[must_use]
pub const fn list_points(message: u32) -> bool {
    matches!(message, 0x0180 | 0x0181 | 0x0189 | 0x0198)
}

/// 16 ビットの RECT (四つの 16 ビットの辺) の形の `rect`。辺は下位の 16 ビット。
///
/// # 契約
/// - 後: 左・上・右・下の下位の語 @test(wow::tests::rects)
#[must_use]
pub const fn narrow_rect(Rect { left, top, right, bottom }: Rect<i32>) -> [u8; 8] {
    let [a, b, ..] = left.to_le_bytes();
    let [c, d, ..] = top.to_le_bytes();
    let [e, f, ..] = right.to_le_bytes();
    let [g, h, ..] = bottom.to_le_bytes();
    [a, b, c, d, e, f, g, h]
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
        fn list_pointers(message in prop_oneof![any::<u32>(), 0x0180u32..=0x01A1]) {
            prop_assert_eq!(list_points(message), [0x0180, 0x0181, 0x0189, 0x0198].contains(&message));
        }

        #[test]
        fn rects(left in any::<i16>(), top in any::<i16>(), right in any::<i16>(), bottom in any::<i16>()) {
            let found = narrow_rect(Rect { left: left.into(), top: top.into(), right: right.into(), bottom: bottom.into() });
            let words: Vec<i16> = found.as_chunks::<2>().0.iter().map(|word| i16::from_le_bytes(*word)).collect();
            prop_assert_eq!(words, vec![left, top, right, bottom]);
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
