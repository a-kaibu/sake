//! MessageBox の箱の寸法。
//!
//! Windows 実機 (guest/msgbox.golden、CI の Windows、96 DPI、書体は Segoe UI の高さ -11) で測った規則。箱はダイアログの単位で
//! 組み、横は [`BASE_X`]/4、縦は [`BASE_Y`]/8 で画素にする (各々を MulDiv)。
//!
//! - 幅の単位は、本文の一番長い行 (画素) を単位にした値 + 28、題名の幅 + 44 画素を単位にした値、ボタンの並びの最小の
//!   幅の、一番大きいもの。[`WIDEST`] を超えない。
//! - 本文の Static は (7, 14) から、幅は箱の幅 - 27、高さは行の数 × 8 + 1 (本文が空なら 2)。
//! - 箱の高さは Static の高さ + 53。ボタンは下から 20 の所に 50 × 14 で、右の端から 10 を空けて右に寄せる。

/// ダイアログの単位の横の基準 (画素)。
pub const BASE_X: i32 = 6;
/// ダイアログの単位の縦の基準 (画素)。本文の 1 行の高さでもある。
pub const BASE_Y: i32 = 13;
/// 箱の一番広い幅 (単位)。
const WIDEST: i32 = 274;
/// 本文を折り返す幅 (画素)。一番広い箱の本文の入る幅。
pub const WRAP: i32 = 369;

/// ボタンの数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    /// 一つ。
    One,
    /// 二つ。
    Two,
    /// 三つ。
    Three,
}

/// ボタン: 項目の番号・押したときの MessageBoxA の答え・名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Button {
    /// ダイアログの項目の番号 (WM_COMMAND で受ける番号)。
    pub id: u32,
    /// 押したときの答え。DM_GETDEFID も既定のボタンのこの値を返す。
    pub answer: u32,
    /// 描く名前 (& の次の文字に下線)。
    pub label: &'static str,
}

/// MessageBoxA の旗 (uType) の読み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    /// 左からのボタン。
    pub buttons: &'static [Button],
    /// 既定のボタンの、左からの番号。
    pub default: usize,
    /// MB_TOPMOST (箱を WS_EX_TOPMOST にする)。
    pub topmost: bool,
}

/// OK だけの箱の OK は、項目の番号が 2 (IDCANCEL) で、答えは 1 (Windows 実機 guest/msgbox.golden の short と ok_idok)。
const OK_ALONE: Button = Button { id: 2, answer: 1, label: "OK" };
const OK: Button = Button { id: 1, answer: 1, label: "OK" };
const CANCEL: Button = Button { id: 2, answer: 2, label: "Cancel" };
const ABORT: Button = Button { id: 3, answer: 3, label: "&Abort" };
const RETRY: Button = Button { id: 4, answer: 4, label: "&Retry" };
const IGNORE: Button = Button { id: 5, answer: 5, label: "&Ignore" };
const YES: Button = Button { id: 6, answer: 6, label: "&Yes" };
const NO: Button = Button { id: 7, answer: 7, label: "&No" };
const TRY_AGAIN: Button = Button { id: 10, answer: 10, label: "&Try Again" };
const CONTINUE: Button = Button { id: 11, answer: 11, label: "&Continue" };

/// MB_DEFMASK の下の桁。
const DEFAULT_SHIFT: u32 = 8;
/// MB_TOPMOST。
const TOPMOST: u32 = 0x0004_0000;

/// uType を読む。
///
/// # 契約
/// - 拒む: 7 以上のボタンの組、アイコン・様式・その他の旗、ボタンの数以上の既定は `None`
/// - 後: 組のボタン (欧米版の名前)・既定・MB_TOPMOST (Windows 実機 guest/msgbox.golden) @test(every_button_set_has_its_answers)
///
/// 篩型で絞らない: 旗はどの値でも (知らない旗は断る)
#[must_use]
pub fn kind(flags: u32) -> Option<Kind> {
    if flags & !(0xF | (0x3 << DEFAULT_SHIFT) | TOPMOST) != 0 {
        return None;
    }
    let buttons: &[Button] = match flags & 0xF {
        0 => &[OK_ALONE],
        1 => &[OK, CANCEL],
        2 => &[ABORT, RETRY, IGNORE],
        3 => &[YES, NO, CANCEL],
        4 => &[YES, NO],
        5 => &[RETRY, CANCEL],
        6 => &[CANCEL, TRY_AGAIN, CONTINUE],
        _ => return None,
    };
    let default = usize::try_from((flags >> DEFAULT_SHIFT) & 0x3).ok()?;
    (default < buttons.len()).then_some(Kind { buttons, default, topmost: flags & TOPMOST != 0 })
}

impl Kind {
    /// ボタンの数。
    #[must_use]
    pub const fn count(&self) -> Count {
        match self.buttons.len() {
            0 | 1 => Count::One,
            2 => Count::Two,
            _ => Count::Three,
        }
    }

    /// Esc と WM_CLOSE の答え: キャンセルがあればそれ、ボタンが OK だけならそれ、他は閉じない。
    #[must_use]
    pub fn escape(&self) -> Option<u32> {
        match self.buttons {
            [only] => Some(only.answer),
            buttons => buttons.iter().find(|button| button.id == CANCEL.id).map(|button| button.answer),
        }
    }
}

/// 画素の長方形 (クライアントの座標)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    /// 左端。
    pub x: i32,
    /// 上端。
    pub y: i32,
    /// 幅。
    pub width: i32,
    /// 高さ。
    pub height: i32,
}

/// 箱の寸法 (画素、クライアントの座標)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// クライアントの幅。
    pub width: i32,
    /// クライアントの高さ。
    pub height: i32,
    /// 本文の Static。
    pub text: Area,
    /// 左からのボタン。[`Count`] の数だけ `Some`。
    pub buttons: [Option<Area>; 3],
}

/// `value * times / by` を、半分は 0 から遠い側へ丸めた値 (MulDiv)。負でない値と正の `by` で使う。
fn scaled(value: i32, times: i32, by: i32) -> Option<i32> {
    let product = i64::from(value).checked_mul(i64::from(times))?;
    let rounded = product.checked_add(i64::from(by).checked_div(2)?)?.checked_div(i64::from(by))?;
    i32::try_from(rounded).ok()
}

/// 単位の長方形を画素にする。
fn area(x: i32, y: i32, width: i32, height: i32) -> Option<Area> {
    Some(Area { x: scaled(x, BASE_X, 4)?, y: scaled(y, BASE_Y, 8)?, width: scaled(width, BASE_X, 4)?, height: scaled(height, BASE_Y, 8)? })
}

/// 本文の一番長い行の幅 `text` (画素)・行の数 `lines` (本文が空なら 0)・題名の幅 `caption` (画素)・ボタンの数 `count` の箱。
///
/// # 契約
/// - 拒む: 負の値か、32 ビットに収まらない大きさ
/// - 後: このファイルの頭の規則の寸法 @test(measured_boxes_are_reproduced) @test(every_box_holds_its_parts)
///
/// 篩型で絞らない: 値はどの値でも (負と溢れは断る)
#[must_use]
pub fn layout(text: i32, lines: i32, caption: i32, count: Count) -> Option<Layout> {
    if text < 0 || lines < 0 || caption < 0 {
        return None;
    }
    let body = scaled(text, 4, BASE_X)?.checked_add(28)?;
    let title = scaled(caption.checked_add(44)?, 4, BASE_X)?;
    let least = match count {
        Count::One => 78,
        Count::Two => 133,
        Count::Three => 189,
    };
    let across = body.max(title).max(least).min(WIDEST);
    let tall = if lines == 0 { 2 } else { lines.checked_mul(8)?.checked_add(1)? };
    let down = tall.checked_add(53)?;
    let button = |x: i32| area(x, down.checked_sub(20)?, 50, 14);
    let last = across.checked_sub(60)?;
    let buttons = match count {
        Count::One => [Some(button(last)?), None, None],
        Count::Two => [Some(button(across.checked_sub(115)?)?), Some(button(last)?), None],
        Count::Three => {
            let middle = last.checked_sub(if across.checked_rem(2)? == 1 { 56 } else { 55 })?;
            [Some(button(across.checked_sub(171)?)?), Some(button(middle)?), Some(button(last)?)]
        }
    };
    Some(Layout { width: scaled(across, BASE_X, 4)?, height: scaled(down, BASE_Y, 8)?, text: area(7, 14, across.checked_sub(27)?, tall)?, buttons })
}

#[cfg(test)]
mod tests {
    use super::{Count, Layout, WRAP, layout};
    use proptest::prelude::*;

    /// (本文の幅, 行, 題名の幅, ボタン, クライアントの大きさ, Static の大きさ, ボタンの左端)。
    type Case = (i32, i32, i32, Count, (i32, i32), (i32, i32), &'static [i32]);

    /// (本文の幅, 行, 題名の幅, ボタン) → (クライアントの幅と高さ, Static の幅と高さ, ボタンの左端)。guest/msgbox.golden の値。
    #[test]
    fn measured_boxes_are_reproduced() {
        let cases: [Case; 16] = [
            (5, 1, 7, Count::One, (117, 101), (77, 15), &[27]),
            (106, 2, 63, Count::One, (149, 114), (108, 28), &[59]),
            (0, 0, 0, Count::One, (117, 89), (77, 3), &[27]),
            (117, 1, 7, Count::One, (159, 101), (119, 15), &[69]),
            (320, 1, 7, Count::One, (362, 101), (321, 15), &[272]),
            (5, 1, 363, Count::One, (407, 101), (366, 15), &[317]),
            (5, 1, 440, Count::One, (411, 101), (371, 15), &[321]),
            (5, 1, 110, Count::One, (155, 101), (114, 15), &[65]),
            (39, 1, 23, Count::Two, (200, 101), (159, 15), &[27, 110]),
            (39, 1, 30, Count::Three, (284, 101), (243, 15), &[27, 110, 194]),
            (243, 1, 30, Count::Two, (285, 101), (245, 15), &[113, 195]),
            (243, 1, 30, Count::Three, (285, 101), (245, 15), &[29, 113, 195]),
            (270, 1, 7, Count::Three, (312, 101), (272, 15), &[56, 140, 222]),
            (276, 1, 7, Count::Three, (318, 101), (278, 15), &[62, 146, 228]),
            (300, 1, 7, Count::Three, (342, 101), (302, 15), &[86, 170, 252]),
            (5, 4, 30, Count::One, (117, 140), (77, 54), &[27]),
        ];
        for (text, lines, caption, count, client, body, lefts) in cases {
            let found = layout(text, lines, caption, count).unwrap();
            let xs: Vec<i32> = found.buttons.iter().flatten().map(|button| button.x).collect();
            assert_eq!(((found.width, found.height), (found.text.width, found.text.height), xs.as_slice()), (client, body, lefts), "{text} {lines} {caption}");
        }
    }

    #[test]
    fn every_button_set_has_its_answers() {
        let sets: [&[u32]; 7] = [&[2], &[1, 2], &[3, 4, 5], &[6, 7, 2], &[6, 7], &[4, 2], &[2, 10, 11]];
        for (flags, ids) in (0u32..).zip(sets) {
            let found = super::kind(flags).unwrap();
            assert_eq!(found.buttons.iter().map(|button| button.id).collect::<Vec<_>>(), ids);
        }
        assert_eq!(super::kind(0).map(|found| (found.buttons[0].answer, found.escape())), Some((1, Some(1))));
        assert_eq!(super::kind(4).and_then(|found| found.escape()), None);
        assert_eq!(super::kind(0x103).map(|found| found.default), Some(1));
        assert_eq!(super::kind(0x100), None);
        assert_eq!(super::kind(0x10), None);
        assert_eq!(super::kind(7), None);
    }

    fn counts() -> impl Strategy<Value = Count> {
        prop_oneof![Just(Count::One), Just(Count::Two), Just(Count::Three)]
    }

    fn holds(found: Layout) -> Result<(), TestCaseError> {
        prop_assert!(found.text.x.saturating_add(found.text.width) <= found.width);
        let buttons: Vec<_> = found.buttons.iter().flatten().collect();
        for button in &buttons {
            prop_assert!(button.x >= 0 && button.x.saturating_add(button.width) <= found.width);
            prop_assert!(button.y >= found.text.y.saturating_add(found.text.height) && button.y.saturating_add(button.height) <= found.height);
        }
        for (left, right) in buttons.iter().zip(buttons.iter().skip(1)) {
            prop_assert!(left.x.saturating_add(left.width) < right.x);
        }
        Ok(())
    }

    proptest! {
        #[test]
        fn every_box_holds_its_parts(text in 0..=WRAP, lines in 0..200i32, caption in 0..4000i32, count in counts()) {
            holds(layout(text, lines, caption, count).unwrap())?;
        }

        #[test]
        fn a_wider_text_never_narrows_the_box(text in 0..WRAP, caption in 0..600i32, count in counts()) {
            let (narrow, wide) = (layout(text, 1, caption, count).unwrap(), layout(text.saturating_add(1), 1, caption, count).unwrap());
            prop_assert!(wide.width >= narrow.width);
        }

        #[test]
        fn negative_sizes_are_refused(text in i32::MIN..0, count in counts()) {
            prop_assert_eq!(layout(text, 1, 0, count), None);
        }
    }
}
