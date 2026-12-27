//! SysListView32 のレポート表示のマウスのボタンが、項目の状態をどう変えるか。
//!
//! Windows 実機 (guest/listclick.golden) で測った決まり:
//! - 修飾キーの無いボタンで選んでいない項目の文字を押すと、押した時に、キーの移動と同じ手順で選ぶ。起点はその項目になる。
//! - 選んでいる項目を左で押すと、押した時はフォーカスと選びをその項目に立てるだけで、他の選びはボタンを離してから外す。右では
//!   他の選びを残す。
//! - Ctrl はボタンを離してから、その項目の選びを入れ替えてフォーカスを移す。起点はその項目になる。
//! - Shift は起点からその項目までを選ぶ。Ctrl の無い Shift は外の選びを外し、Ctrl のある Shift は残す。起点は変えない。
//! - 文字の無い所を押すと、ボタンを離してから、フォーカスのある項目の選びを外して他の選びも全て外す。Ctrl なら何もしない。
//! - 一つしか選べない一覧は修飾キーに依らず、押した時に行う。文字の無い所はボタンを待たない。
//! - ダブルクリックは項目を変えず、ボタンを待たない。文字の無い所の左は、押した所の手順を行う。
//! - 項目の文字を押して待つ間に境を越えて動くと、離した後の手順とフォーカスは捨てる。Ctrl ならその項目にフォーカスと選びを
//!   立て (他の選びは残す)、他はその項目にフォーカスと選びを立てる組をもう一度尋ねる (guest/listdrag.golden)。
//! - フォーカスの無い一覧は、項目を押せばボタンを離した後でフォーカスを取る。文字の無い所を左で押すと、ボタンを待つ前に
//!   フォーカスを取り、クリックを知らせない。

use sake_geom::Point;

use super::keys::{Follow, Held, Listing, Phase, after_release, emptied, moved, others, range};
use super::scroll::View;
use super::{Change, FOCUSED, SELECTED, next};

#[cfg(test)]
mod tests;

/// 押したボタン。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// 左。
    Left,
    /// 右。
    Right,
}

/// 押した所。
#[derive(Clone, Copy, Debug)]
pub struct Clicked {
    /// 文字を押した項目。文字の無い所なら `None`。
    pub item: Option<u32>,
    /// ボタン。
    pub button: Button,
    /// ダブルクリックか。
    pub double: bool,
    /// Shift と Ctrl。
    pub held: Held,
    /// 一覧にフォーカスがあるか。
    pub focused: bool,
}

/// 一覧がフォーカスを取る時。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focusing {
    /// 取らない。
    Keep,
    /// ボタンを待つ前。
    Before,
    /// ボタンを離した後。
    After,
}

/// ボタンを押した結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Click {
    /// 選びの起点。
    pub mark: Option<u32>,
    /// ボタンを待つ前の手順。
    pub before: Vec<Phase>,
    /// ボタンを離した後の手順。
    pub after: Vec<Phase>,
    /// ボタンが離れるのを待つか。
    pub waits: bool,
    /// フォーカスを取る時。
    pub focus: Focusing,
    /// NM_CLICK か NM_RCLICK か NM_DBLCLK か NM_RDBLCLK を知らせるか。
    pub tells: bool,
    /// 親がフォーカスを手放すのを拒んだら、離した後で選びを外す、元のフォーカスの項目。
    pub settle: Option<u32>,
    /// 離す前に境を越えて動いたら行う手順 ([`super::drag`])。ドラッグを測っていない組は `None`。
    pub drag: Option<Vec<Phase>>,
}

/// MK_SHIFT と MK_CONTROL。
const MK_SHIFT: u32 = 0x0004;
const MK_CONTROL: u32 = 0x0008;
/// LVKF_CONTROL と LVKF_SHIFT。
const LVKF_CONTROL: u32 = 0x0002;
const LVKF_SHIFT: u32 = 0x0004;

/// ボタンのメッセージの lParam が指すクライアントの座標。
///
/// # 契約
/// - 後: 下の 2 バイトが横、上の 2 バイトが縦 (符号付き) @test(the_message_words_name_the_point_and_keys)
#[must_use]
pub const fn position(lparam: u32) -> Point<i16> {
    let [a, b, c, d] = lparam.to_le_bytes();
    Point { x: i16::from_le_bytes([a, b]), y: i16::from_le_bytes([c, d]) }
}

/// ボタンのメッセージの wParam の Shift と Ctrl。
///
/// # 契約
/// - 後: MK_SHIFT と MK_CONTROL のとおり @test(the_message_words_name_the_point_and_keys)
#[must_use]
pub const fn keys_held(wparam: u32) -> Held {
    Held { shift: wparam & MK_SHIFT != 0, control: wparam & MK_CONTROL != 0 }
}

/// 知らせの uKeyFlags (LVKF_*)。
///
/// # 契約
/// - 後: Ctrl は 2、Shift は 4 の和 @test(the_message_words_name_the_point_and_keys)
#[must_use]
pub const fn key_flags(held: Held) -> u32 {
    let control = if held.control { LVKF_CONTROL } else { 0 };
    let shift = if held.shift { LVKF_SHIFT } else { 0 };
    control | shift
}

/// 項目 `item` が下の端で一部だけ見える行か、それより下か。
///
/// # 契約
/// - 後: 先頭の行から数えてページの行数以上なら真 @test(only_rows_past_the_page_are_partly_seen)
#[must_use]
pub const fn partly_seen(item: u32, view: View) -> bool {
    item >= view.top.saturating_add(view.page)
}

/// クライアントの座標の点の画面の座標。
///
/// # 契約
/// - 後: クライアントの左上を足し、端で止まる @test(a_screen_point_is_the_corner_plus_the_position)
#[must_use]
pub fn on_screen(corner: Point<i32>, at: Point<i16>) -> Point<i32> {
    Point { x: corner.x.saturating_add(i32::from(at.x)), y: corner.y.saturating_add(i32::from(at.y)) }
}

/// 文字の無い所を押した結果。測っていない組は `None`。
fn outside(list: Listing<'_>, focus: Option<u32>, clicked: Clicked) -> Option<Click> {
    let Clicked { button, double, held, focused, item: _ } = clicked;
    let plain = !held.shift && !held.control;
    let mut click = Click { mark: list.mark, before: Vec::new(), after: Vec::new(), waits: !double && !list.single, focus: Focusing::Keep, tells: true, settle: None, drag: None };
    if double {
        if button != Button::Left || !plain || !focused {
            return None;
        }
        click.before = emptied(focus);
        return Some(click);
    }
    if !focused {
        if button != Button::Left || !plain {
            return None;
        }
        click.focus = Focusing::Before;
        click.tells = false;
    }
    if list.single {
        if button == Button::Right && !plain {
            return None;
        }
        click.before = emptied(focus);
    } else if held.shift || button == Button::Right && held.control {
        return None;
    } else if !held.control {
        click.after = emptied(focus);
    }
    Some(click)
}

/// 項目 `item` の文字を押した結果。測っていない組は `None`。
fn inside(list: Listing<'_>, focus: Option<u32>, item: u32, clicked: Clicked) -> Option<Click> {
    let Clicked { button, double, held, .. } = clicked;
    let plain = !held.shift && !held.control;
    if (double || button == Button::Right) && !plain {
        return None;
    }
    let mut click = Click { mark: Some(item), before: Vec::new(), after: Vec::new(), waits: !double, focus: Focusing::After, tells: true, settle: None, drag: None };
    if double {
        click.mark = list.mark;
        click.focus = Focusing::Keep;
        return Some(click);
    }
    let chosen = *list.states.get(usize::try_from(item).ok()?)? & SELECTED != 0;
    let left = focus.filter(|&at| at != item);
    let both = Follow::Select { item, refocus: false, clear: false };
    if list.single {
        click.before = moved(list, focus, item, Held { shift: false, control: false }).phases;
        click.settle = left;
    } else if held.shift {
        let mark = list.mark?;
        click.mark = list.mark;
        click.before = range(list.states, mark, item, !held.control);
        click.before.push(after_release(focus, item, both));
        if held.control {
            click.after = vec![Phase::Follow(Follow::Focus(item))];
        }
    } else if held.control {
        let toggle = Follow::Marked { item, bits: if chosen { 0 } else { SELECTED } };
        click.after = vec![after_release(focus, item, toggle)];
    } else if chosen {
        click.before = vec![after_release(focus, item, both)];
        if button == Button::Left {
            click.after = others(list.states, item);
        }
    } else {
        click.before = moved(list, focus, item, held).phases;
        click.settle = left;
    }
    click.drag = if list.single || !held.control {
        Some(vec![Phase::Change(Change { item, mask: FOCUSED | SELECTED, bits: FOCUSED | SELECTED })])
    } else if held.shift {
        None
    } else {
        Some(vec![after_release(focus, item, both)])
    };
    Some(click)
}

/// 一覧でボタンを押したときに行うこと。測っていない組は `None`。
///
/// # 契約
/// - 拒む: 測っていない修飾キーとボタンの組、起点の無い一覧の Shift、項目の無い番号
/// - 後: 上の決まりの手順。親が何も拒まなければ、フォーカスは一つ以下で、一つしか選べない一覧の選びは一つ以下 @test(a_click_keeps_one_focus_and_single_selection) @test(a_plain_left_click_selects_only_the_item) @test(sake::guests listclick::the_default_host_matches_windows)
#[must_use]
pub fn click(list: Listing<'_>, clicked: Clicked) -> Option<Click> {
    let focus = next(list.states, None, FOCUSED);
    match clicked.item {
        Some(item) => inside(list, focus, item, clicked),
        None => outside(list, focus, clicked),
    }
}
