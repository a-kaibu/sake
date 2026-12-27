//! MessageBox の箱の寸法。
//!
//! Windows 実機 (guest/msgbox.golden、CI の Windows、96 DPI、書体は Segoe UI の高さ -11) で測った規則。箱はダイアログの単位で
//! 組み、横は [`BASE_X`]/4、縦は [`BASE_Y`]/8 で画素にする (各々を MulDiv)。
//!
//! - 幅の単位は、本文の一番長い行 (画素) を単位にした値 + 28、題名の幅 + 44 画素を単位にした値、ボタンの並びの最小の
//!   幅の、一番大きいもの。[`WIDEST`] を超えない。
//! - 本文の Static は (7, 14) から、幅は箱の幅 - 27、高さは行の数 × 8 + 1 (本文が空なら 2)。
//! - 箱の高さは Static の高さ + 53。ボタンは下から 20 の所に 50 × 14 で、右の端から 10 を空けて右に寄せる。

use sake_geom::Rect;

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

/// 本文の一つ分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    /// 行の終わり (CR・LF・CRLF・LFCR で一つ)。
    Break,
    /// タブ (行の頭から平均の幅の 8 倍ごとの所へ進む)。
    Tab,
    /// 空白。折り返した所の一つは消える。
    Blank(i32),
    /// 他の文字。
    Letter(i32),
}

/// 折り返した行一つ: 本文の一つ分の番号の範囲と、描く幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    /// 行の頭。
    pub start: usize,
    /// 行の終わりの次。
    pub end: usize,
    /// 幅 (画素)。
    pub width: i32,
}

/// 幅 `across` の所から一つ分 `glyph` を置いた後の幅。`tab` はタブの間隔。
fn advanced(across: i32, glyph: Glyph, tab: i32) -> Option<i32> {
    match glyph {
        Glyph::Break => Some(across),
        Glyph::Tab => across.checked_div(tab)?.checked_add(1)?.checked_mul(tab),
        Glyph::Blank(width) | Glyph::Letter(width) => across.checked_add(width),
    }
}

/// 本文を幅 [`WRAP`] で折り返す (DT_WORDBREAK と DT_EDITCONTROL: 一行に入らない単語は文字の所で折る)。`tab` はタブの間隔。
///
/// # 契約
/// - 拒む: 正でない `tab`、負の幅、32 ビットに収まらない大きさは `None`
/// - 後: 空でない本文の行を上から順に (空の行も)。幅は一文字の行を除いて [`WRAP`] 以下 @test(words_wrap_at_blanks_and_long_words_break) @test(no_line_is_wider_than_the_box)
#[must_use]
pub fn wrap(glyphs: &[Glyph], tab: i32) -> Option<Vec<Line>> {
    if tab <= 0 || glyphs.iter().any(|glyph| matches!(glyph, Glyph::Blank(width) | Glyph::Letter(width) if *width < 0)) {
        return None;
    }
    let mut lines = Vec::new();
    if glyphs.is_empty() {
        return Some(lines);
    }
    let (mut start, mut across) = (0usize, 0i32);
    // 今の行の最後の空白の番号と、そこまでの幅。
    let mut blank: Option<(usize, i32)> = None;
    let mut at = 0usize;
    while let Some(&glyph) = glyphs.get(at) {
        if glyph == Glyph::Break {
            lines.push(Line { start, end: at, width: across });
            at = at.checked_add(1)?;
            (start, across, blank) = (at, 0, None);
            continue;
        }
        let next = advanced(across, glyph, tab)?;
        if next > WRAP && at > start {
            let (end, width, resume) = match (glyph, blank) {
                (Glyph::Blank(_) | Glyph::Tab, _) => (at, across, at.checked_add(1)?),
                (_, Some((space, width))) => (space, width, space.checked_add(1)?),
                (_, None) => (at, across, at),
            };
            lines.push(Line { start, end, width });
            (start, across, blank, at) = (resume, 0, None, resume);
            continue;
        }
        if matches!(glyph, Glyph::Blank(_) | Glyph::Tab) {
            // 行を分けた空白の幅は行の幅に数える (guest/msgbox.golden)。
            blank = Some((at, next));
        }
        across = next;
        at = at.checked_add(1)?;
    }
    lines.push(Line { start, end: at, width: across });
    Some(lines)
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

    /// Esc と WM_CLOSE の答え: 番号が 2 (IDCANCEL) のボタン (キャンセルか、OK だけの箱の OK) の答え。無ければ閉じない。
    #[must_use]
    pub fn escape(&self) -> Option<u32> {
        self.buttons.iter().find(|button| button.id == CANCEL.id).map(|button| button.answer)
    }
}

/// 箱の輪がキーを押した (WM_KEYDOWN) ときにすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Enter: フォーカスのある押しボタンの WM_COMMAND を送る。
    Enter,
    /// Esc: IDCANCEL の WM_COMMAND を送る (キャンセルの無い組は無視し、OK だけの箱は閉じる)。
    Cancel,
    /// フォーカスを隣の押しボタンへ移す (端は反対の端へ)。
    Move(Way),
    /// アクセスキーの文字で、同じ文字のボタンがある (Windows 実機で測っていない)。
    Letter,
    /// 宛先へ配るだけ。
    Pass,
}

/// フォーカスを移す向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// 右へ。
    Next,
    /// 左へ。
    Previous,
}

/// 仮想キー `vk` を押したとき (`shift` は Shift を押しているか) の箱の輪の動き。
///
/// # 契約
/// - 後: Enter・Esc・Tab・矢印は Windows 実機 (guest/msgbox.golden) の動き、ボタンのアクセスキーの文字は [`Press::Letter`]、他は [`Press::Pass`] @test(keys_move_between_the_buttons)
#[must_use]
pub fn press(kind: &Kind, vk: u32, shift: bool) -> Press {
    match vk {
        0x0D => Press::Enter,
        0x1B => Press::Cancel,
        0x09 => Press::Move(if shift { Way::Previous } else { Way::Next }),
        0x27 | 0x28 => Press::Move(Way::Next),
        0x25 | 0x26 => Press::Move(Way::Previous),
        _ if kind.buttons.iter().any(|button| mnemonic(button.label).is_some_and(|letter| u32::from(letter.to_ascii_uppercase()) == vk)) => Press::Letter,
        _ => Press::Pass,
    }
}

/// ボタンの名前の & の次の文字。
fn mnemonic(label: &str) -> Option<u8> {
    let mut bytes = label.bytes();
    bytes.find(|&byte| byte == b'&')?;
    bytes.next()
}

/// `buttons` の `at` 番目から `way` の向きの隣。
///
/// # 契約
/// - 拒む: ボタンが無いか、`at` が並びの外なら `None`
/// - 後: 端は反対の端へ回る @test(keys_move_between_the_buttons)
#[must_use]
pub fn beside<T: Copy>(buttons: &[T], at: usize, way: Way) -> Option<T> {
    let (before, rest) = buttons.split_at_checked(at)?;
    let (_, after) = rest.split_first()?;
    match way {
        Way::Next => after.first().or_else(|| buttons.first()),
        Way::Previous => before.last().or_else(|| buttons.last()),
    }
    .copied()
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
    /// クライアントの幅と高さ (ダイアログの単位)。
    pub units: (i32, i32),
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

/// 箱に入れる文字の、測った大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Measured {
    /// 本文の一番長い行の幅 (画素)。
    pub text: i32,
    /// 本文の行の数 (本文が空なら 0)。
    pub lines: i32,
    /// 題名の幅 (画素)。
    pub caption: i32,
}

/// 文字の大きさが `measured`、ボタンの数が `count` の箱。
///
/// # 契約
/// - 拒む: 負の値か、32 ビットに収まらない大きさ
/// - 後: このファイルの頭の規則の寸法 @test(measured_boxes_are_reproduced) @test(every_box_holds_its_parts)
#[must_use]
pub fn layout(measured: Measured, count: Count) -> Option<Layout> {
    let Measured { text, lines, caption } = measured;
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
    Some(Layout { width: scaled(across, BASE_X, 4)?, height: scaled(down, BASE_Y, 8)?, text: area(7, 14, across.checked_sub(27)?, tall)?, buttons, units: (across, down) })
}

/// 画面の幅と縦の余地が `room` (画素) のときの、箱 `layout` の左上 (画素)。
///
/// Windows 実機の 1024 × 768 の画面で測った: 横はダイアログの単位で画面の半分から箱の半分を引く。縦は余地からクライアントの高さ (画素) を
/// 引いた半分を単位にする。どちらも単位を画素に戻す。縦の余地は作業の領域の高さ + 15 (743)。
///
/// # 契約
/// - 拒む: 負の値か、32 ビットに収まらない大きさ
/// - 後: 上の計算の左上 @test(the_box_is_centered_as_measured)
#[must_use]
pub fn origin(room: Room, layout: &Layout) -> Option<(i32, i32)> {
    if room.across < 0 || room.down < 0 {
        return None;
    }
    let half = |value: i32| value.checked_div(2);
    let x = half(scaled(room.across, 4, BASE_X)?)?.checked_sub(half(layout.units.0)?)?;
    let y = scaled(half(room.down.checked_sub(scaled(layout.units.1, BASE_Y, 8)?)?)?.max(0), 8, BASE_Y)?;
    Some((scaled(x.max(0), BASE_X, 4)?, scaled(y.max(0), BASE_Y, 8)?))
}

/// 本文の下の、ボタンを置く帯の高さ (画素)。
const STRIP: i64 = 42;

/// 作業の領域の高さに足す、箱を置く縦の余地 (画素)。
const ROOM_MARGIN: i32 = 15;

/// 箱を置く画面の幅と縦の余地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// 画面の幅。
    pub across: i32,
    /// 縦の余地。
    pub down: i32,
}

/// 作業の領域 `work` での [`origin`] に渡す幅と余地。
///
/// # 契約
/// - 後: 幅は領域の幅、余地は領域の高さ + 15 (端で止まる) @test(the_room_is_the_work_area_and_a_margin)
#[must_use]
pub const fn room(work: Rect<i32>) -> Room {
    Room { across: work.right.saturating_sub(work.left), down: work.bottom.saturating_sub(work.top).saturating_add(ROOM_MARGIN) }
}

/// 背景を上の白と下の帯に分ける行。
///
/// # 契約
/// - 後: 高さから帯の高さを引いた行 (0 より上) @test(the_strip_is_at_the_bottom)
#[must_use]
pub fn split(height: i64) -> i64 {
    height.saturating_sub(STRIP).max(0)
}

/// WM_COMMAND の `wparam` が BN_CLICKED なら、ボタンの番号。
///
/// # 契約
/// - 後: 上位の 16 ビット (通知の番号) が 0 なら下位の 16 ビット、他は `None` @test(only_clicks_name_a_button)
#[must_use]
pub const fn clicked(wparam: u32) -> Option<u32> {
    let [low0, low1, high0, high1] = wparam.to_le_bytes();
    match (high0, high1) {
        (0, 0) => Some(u32::from_le_bytes([low0, low1, 0, 0])),
        _ => None,
    }
}

/// 本文の字の平均の幅 `average` のときのタブの間隔。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 平均の幅の 8 倍 @test(tabs_stop_at_multiples)
#[must_use]
pub const fn tab_width(average: i32) -> Option<i32> {
    average.checked_mul(8)
}

/// 左端からの位置 `x` の次の、幅 `tab` ごとのタブの位置 (`tab` が 0 以下なら `x`)。
///
/// # 契約
/// - 後: `tab` が正なら `x` より右の最初の倍数 (負でない `x`)、他は `x` @test(tabs_stop_at_multiples)
#[must_use]
pub const fn tab_stop(Step { x, by: tab }: Step) -> i64 {
    match x.checked_div(tab) {
        Some(passed) if tab > 0 => passed.saturating_add(1).saturating_mul(tab),
        _ => x,
    }
}

/// 行の中の位置 `x` と、そこからの幅 `by`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// 位置。
    pub x: i64,
    /// 幅。
    pub by: i64,
}

/// 幅 `by` の字の後の位置。
///
/// # 契約
/// - 後: 和 (端で止まる) @test(tabs_stop_at_multiples)
#[must_use]
pub const fn past(Step { x, by }: Step) -> i64 {
    x.saturating_add(by)
}

/// 本文の `row` 行目の上端。
///
/// # 契約
/// - 後: 行の数に [`BASE_Y`] を掛けた値 (端で止まる) @test(tabs_stop_at_multiples)
#[must_use]
pub fn line_top(row: i64) -> i64 {
    row.saturating_mul(i64::from(BASE_Y))
}

#[cfg(test)]
mod tests {
    #[test]
    fn keys_move_between_the_buttons() {
        use super::{Press, Way, beside, press};
        let yes_no = super::kind(4).unwrap();
        assert_eq!(press(&yes_no, 0x0D, false), Press::Enter);
        assert_eq!(press(&yes_no, 0x1B, false), Press::Cancel);
        assert_eq!(press(&yes_no, 0x09, true), Press::Move(Way::Previous));
        assert_eq!(press(&yes_no, 0x27, false), Press::Move(Way::Next));
        assert_eq!(press(&yes_no, u32::from(b'Y'), false), Press::Letter);
        assert_eq!(press(&yes_no, u32::from(b'X'), false), Press::Pass);
        assert_eq!(press(&super::kind(0).unwrap(), 0x20, false), Press::Pass);
        assert_eq!([beside(&[5, 6, 7], 0, Way::Previous), beside(&[5, 6, 7], 2, Way::Next), beside(&[5], 0, Way::Next), beside(&[5], 1, Way::Next)], [Some(7), Some(5), Some(5), None]);
    }

    use super::{Count, Glyph, Layout, Measured, Room, Step, WRAP, clicked, layout, line_top, past, room, split, tab_stop, tab_width, wrap};
    use proptest::prelude::*;
    use sake_geom::Rect;

    proptest! {
        #[test]
        fn the_room_is_the_work_area_and_a_margin(left in -1000i32..1000, top in -1000i32..1000, width in 0i32..4000, height in 0i32..4000) {
            let work = Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
            prop_assert_eq!(room(work), Room { across: width, down: height.saturating_add(15) });
        }

        #[test]
        fn the_strip_is_at_the_bottom(height in any::<i64>()) {
            let got = split(height);
            prop_assert_eq!(got, height.saturating_sub(42).max(0));
        }

        #[test]
        fn only_clicks_name_a_button(wparam in any::<u32>()) {
            prop_assert_eq!(clicked(wparam), (wparam >> 16 == 0).then_some(wparam & 0xFFFF));
        }

        #[test]
        fn tabs_stop_at_multiples(x in 0i64..100_000, tab in -10i64..500, average in any::<i32>(), row in 0i64..1000) {
            let got = tab_stop(Step { x, by: tab });
            if tab > 0 {
                prop_assert!(got > x && got.saturating_sub(x) <= tab && got.checked_rem(tab) == Some(0));
            } else {
                prop_assert_eq!(got, x);
            }
            prop_assert_eq!(tab_width(average).map(i64::from), i32::try_from(i64::from(average).saturating_mul(8)).ok().map(i64::from));
            prop_assert_eq!(past(Step { x, by: tab }), x.saturating_add(tab));
            prop_assert_eq!(line_top(row), row.saturating_mul(13));
        }
    }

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
            let found = layout(Measured { text, lines, caption }, count).unwrap();
            let xs: Vec<i32> = found.buttons.iter().flatten().map(|button| button.x).collect();
            assert_eq!(((found.width, found.height), (found.text.width, found.text.height), xs.as_slice()), (client, body, lefts), "{text} {lines} {caption}");
        }
    }

    proptest! {
        /// 次へ進むと、全てのボタンを一度ずつ通って元へ戻り、前へ戻ると進んだ道を逆に辿る。
        #[test]
        fn moving_visits_every_button(at in 0usize..6, count in 1usize..6) {
            let at = at.checked_rem(count).unwrap_or(0);
            let buttons: Vec<usize> = (0..count).collect();
            let walk = |way| std::iter::successors(Some(at), |at| super::beside(&buttons, *at, way)).take(count).collect::<Vec<_>>();
            let next = walk(super::Way::Next);
            let back = walk(super::Way::Previous);
            prop_assert!(next.iter().zip(next.iter().skip(1)).all(|(one, other)| one.saturating_add(1) == *other || (one.saturating_add(1) == count && *other == 0)));
            prop_assert_eq!(next.last().and_then(|last| super::beside(&buttons, *last, super::Way::Next)), Some(at));
            let back: Vec<usize> = back.iter().take(1).chain(back.iter().skip(1).rev()).copied().collect();
            prop_assert_eq!(back, next);
        }

        /// 閉じるボタンと Esc は、一つだけのボタンか、取り消しのボタンの答えになり、どちらも無ければ何も答えない。
        #[test]
        fn closing_answers_like_cancel(flags in 0u32..7, place in 0u32..4, topmost: bool) {
            if let Some(found) = super::kind(flags | place << 8 | if topmost { 0x4_0000 } else { 0 }) {
                let answers: Vec<u32> = found.buttons.iter().map(|button| button.answer).collect();
                let expected = if let [only] = answers[..] { Some(only) } else { answers.contains(&2).then_some(2) };
                prop_assert_eq!(found.escape(), expected);
            }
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

    /// 1 文字 9 画素の "m" と 4 画素の空白の本文。
    fn body(text: &str) -> Vec<Glyph> {
        text.chars()
            .map(|letter| match letter {
                '\n' => Glyph::Break,
                '\t' => Glyph::Tab,
                ' ' => Glyph::Blank(4),
                _ => Glyph::Letter(9),
            })
            .collect()
    }

    /// 行の頭・終わり・幅。
    fn found(text: &str) -> Vec<(usize, usize, i32)> {
        wrap(&body(text), 48).unwrap().iter().map(|line| (line.start, line.end, line.width)).collect()
    }

    #[test]
    fn words_wrap_at_blanks_and_long_words_break() {
        // 41 文字で 369 画素 (Windows 実機の solid_60: 2 行で幅 369)。
        assert_eq!(found(&"m".repeat(60)), [(0, 41, 369), (41, 60, 171)]);
        let two = format!("{} {}", "m".repeat(30), "m".repeat(20));
        assert_eq!(found(&two), [(0, 30, 274), (31, 51, 180)]);
        assert_eq!(found("m\n\nm"), [(0, 1, 9), (2, 2, 0), (3, 4, 9)]);
        assert_eq!(found("m\tm"), [(0, 3, 57)]);
        assert_eq!(found(""), []);
    }

    fn glyphs() -> impl Strategy<Value = Vec<Glyph>> {
        proptest::collection::vec(prop_oneof![Just(Glyph::Break), Just(Glyph::Tab), (1..20i32).prop_map(Glyph::Blank), (1..400i32).prop_map(Glyph::Letter)], 0..200)
    }

    proptest! {
        #[test]
        fn no_line_is_wider_than_the_box(glyphs in glyphs(), tab in 1..100i32) {
            let lines = wrap(&glyphs, tab).unwrap();
            for line in &lines {
                prop_assert!(line.width <= WRAP || line.end.saturating_sub(line.start) <= 1);
            }
            // 行は本文の順で重ならず、行の間で消えるのは行の終わりか空白かタブの一つだけ。
            for (above, below) in lines.iter().zip(lines.iter().skip(1)) {
                prop_assert!(below.start == above.end || below.start == above.end.saturating_add(1));
            }
            prop_assert_eq!(lines.last().map_or(0, |line| line.end), glyphs.len());
        }
    }

    #[test]
    fn the_box_is_centered_as_measured() {
        let size = |text, lines| layout(Measured { text, lines, caption: 7 }, Count::One).unwrap();
        let origin = |found: Layout| super::origin(Room { across: 1024, down: 743 }, &found);
        assert_eq!(origin(size(5, 1)), Some((453, 322)));
        assert_eq!(origin(size(106, 2)), Some((438, 314)));
        for (lines, top) in [(0, 327), (1, 322), (3, 309), (4, 301), (9, 270)] {
            assert_eq!(origin(size(5, lines)).map(|at| at.1), Some(top), "{lines}");
        }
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
            holds(layout(Measured { text, lines, caption }, count).unwrap())?;
        }

        #[test]
        fn a_wider_text_never_narrows_the_box(text in 0..WRAP, caption in 0..600i32, count in counts()) {
            let (narrow, wide) = (Measured { text, lines: 1, caption }, Measured { text: text.saturating_add(1), lines: 1, caption });
            let (narrow, wide) = (layout(narrow, count).unwrap(), layout(wide, count).unwrap());
            prop_assert!(wide.width >= narrow.width);
        }

        #[test]
        fn negative_sizes_are_refused(text in i32::MIN..0, count in counts()) {
            prop_assert_eq!(layout(Measured { text, lines: 1, caption: 0 }, count), None);
        }
    }
}
