//! コンボボックスの外の一行の Edit への、キーと文字の入力。計算は [`sake_user32_core::typing`]。
//!
//! Windows 実機 (guest/editline.golden):
//! - WM_CHAR は 1 を返す。文字が変われば、最後のエラーを 0 にして、親へ EN_UPDATE、描き直しの WM_CTLCOLOREDIT、EN_CHANGE の順に送る。
//!   変わらなければ (先頭の Backspace) 何も送らず、最後のエラーも変えない。
//! - WM_KEYDOWN は 1 を返す。VK_DELETE は文字の入力と同じ順に知らせ、VK_HOME と VK_END はいつも、VK_LEFT と VK_RIGHT はキャレットが
//!   動くときだけ描き直す。WM_KEYUP は 0 を返す。
//! - WM_LBUTTONDOWN は、フォーカスが無ければ取り、キャレットを置いて描き直し、マウスを捕まえる。WM_LBUTTONUP は捕まえをやめる。
//!   マウスのメッセージはどれも 1 を返す。

use sake_geom::Point;
use sake_user32_core::control::calc::{Along, point_word};
use sake_user32_core::template::Styles;
use crate::seq::Words;
use sake::end::End;
use sake::win::api::{TRUE, unsupported};
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};

use crate::cases::User32Case;
use sake_user32_core::keys::{VK_CONTROL, VK_SHIFT};
use crate::seq::{self, Done, Effect, Hold, Step};
use crate::{Hwnd, User, needs};

use sake_user32_core::selection::Selection;
use sake_user32_core::typing::{Edited, Motion, character, delete, motion, position};

use super::edit::{EN_CHANGE, EN_UPDATE, select};
use super::focus::notice;
use super::button::WM_CAPTURECHANGED;
use super::Kind;

/// 関数の名前 (扱わない使い方の報告)。
const API: &str = "ControlProc";

/// Edit `edit` の文字と選択。
fn contents(user: &User, edit: Hwnd) -> Result<(&[u16], Selection), End> {
    let (window, control) = super::paint::control(user, edit)?;
    let Kind::Edit { selection, .. } = control.kind else {
        return Err(state("入力を受ける Edit が無い"));
    };
    if !super::kind::plain_edit(&control.kind, Styles { style: window.style, ex_style: window.ex_style }) {
        return Err(unsupported(API, User32Case::UnmeasuredControlMessage));
    }
    Ok((window.text.units(), selection))
}

/// Edit `edit` の選択を空にして、キャレットを `caret` に置く。
fn place_caret(user: &mut User, edit: Hwnd, caret: u32) -> Result<(), End> {
    select(user, edit, Selection::default().chosen(caret..caret, caret))
}

/// `units` の始めから一文字目、二文字目、と順の終わりまでの、Edit `edit` のフォントでの幅。
fn ends(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd, units: &[u16]) -> Result<Vec<i64>, End> {
    let text = sake::win::kernel32::codepage::ansi(units, ctx.core().code_page).ok_or(unsupported(API, User32Case::ControlTextMarks))?;
    let dc = super::paint::control_dc(ctx, edit, false)?;
    let mut ends = Vec::new();
    for count in 1..=text.len() {
        let start = text.get(..count).ok_or(state("Edit の文字の位置"))?;
        ends.push(needs::text_size(ctx, dc, start)?.width);
    }
    needs::discard_dc(ctx, dc);
    Ok(ends)
}

/// 文字 `units` が Edit `edit` の幅に収まるかを確かめる (はみ出す文字の横送りは測っていない)。
fn fits(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd, units: &[u16]) -> Result<(), End> {
    let (left, right) = super::edit::margins(ctx, edit)?;
    let window = super::paint::control(ctx.dll(), edit)?.0;
    let room = super::kind::frame(window.ex_style).room(window.client().size().width, sake_user32_core::edit_frame::Margins { left, right });
    if ends(ctx, edit, units)?.iter().any(|end| *end > room) {
        return Err(unsupported(API, User32Case::ControlTextLargerThanControl));
    }
    Ok(())
}

/// 入力の結果 `edited` を Edit `edit` に書き、知らせて描き直し、1 を返す。
fn apply(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd, edited: Edited) -> Result<Reply, End> {
    let Edited::Changed { units, caret } = edited else {
        return Ok(Reply::Return(TRUE));
    };
    fits(ctx, edit, &units)?;
    let user = ctx.dll_mut();
    user.windows.get_mut(edit).ok_or(state("文字を持つ Edit が無い"))?.text = sake::text::Wide::new(units);
    place_caret(user, edit, caret)?;
    let mut steps = vec![Step::Succeed, notice(ctx.dll(), edit, EN_UPDATE)?];
    if ctx.dll().windows.shown(edit) {
        steps.extend(super::paint::line_steps(ctx.dll(), edit)?);
    }
    steps.push(notice(ctx.dll(), edit, EN_CHANGE)?);
    let thread = ctx.at().thread;
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// Edit `edit` の WM_CHAR。
///
/// # 契約
/// - 拒む: [`character`] の拒む入力、[`super::paint::plain_edit`] でない Edit、幅を超える文字なら `End`
/// - 後: モジュールの説明の動き @test(sake::guests editline::the_default_host_matches_windows)
pub(super) fn char_message(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd, wparam: u32) -> Result<Reply, End> {
    let unmeasured = || unsupported(API, User32Case::UnmeasuredControlMessage);
    let (units, selection) = contents(ctx.dll(), edit)?;
    let unit = u16::try_from(wparam).map_err(|_| unmeasured())?;
    let edited = character(units, selection, unit).ok_or_else(unmeasured)?;
    apply(ctx, edit, edited)
}

/// Edit `edit` の WM_KEYDOWN。
///
/// # 契約
/// - 拒む: 測っていないキー、Shift か Control を押したままのキャレットのキーと VK_DELETE、空でない選択でのそれらのキーなら `End`
/// - 後: モジュールの説明の動き @test(sake::guests editline::the_default_host_matches_windows)
pub(super) fn key_down(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd, wparam: u32) -> Result<Reply, End> {
    let unmeasured = || unsupported(API, User32Case::UnmeasuredControlMessage);
    let moved = match wparam {
        0x23 => Motion::End,
        0x24 => Motion::Home,
        0x25 => Motion::Left,
        0x27 => Motion::Right,
        0x2E => {
            held_modifiers(ctx)?;
            let (units, selection) = contents(ctx.dll(), edit)?;
            let edited = delete(units, selection).ok_or_else(unmeasured)?;
            return apply(ctx, edit, edited);
        }
        // 文字を打つキー (空白・数字・英字・Backspace・Shift・VK_PACKET) は、後の WM_CHAR で文字が変わる。
        0x08 | 0x10 | 0x20 | 0x30..=0x39 | 0x41..=0x5A | 0xE7 => return Ok(Reply::Return(TRUE)),
        _ => return Err(unmeasured()),
    };
    held_modifiers(ctx)?;
    let (units, selection) = contents(ctx.dll(), edit)?;
    let len = u32::try_from(units.len()).map_err(|_| state("Edit の文字の長さが 32 ビットを超えた"))?;
    let caret = motion(len, selection, moved).ok_or_else(unmeasured)?;
    if matches!(moved, Motion::Left | Motion::Right) && selection.ends() == (caret, caret) {
        return Ok(Reply::Return(TRUE));
    }
    place_caret(ctx.dll_mut(), edit, caret)?;
    let mut steps = vec![Step::Succeed];
    if ctx.dll().windows.shown(edit) {
        steps.extend(super::paint::line_steps(ctx.dll(), edit)?);
    }
    let thread = ctx.at().thread;
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// MK_LBUTTON。
const MK_LBUTTON: u32 = 0x0001;
/// MK_SHIFT と MK_CONTROL。
const MK_SHIFT_OR_CONTROL: u32 = 0x000C;

/// Edit `edit` のクライアントの `lparam` の所を押したときのキャレットの位置。
fn caret_at(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd, lparam: u32) -> Result<u32, End> {
    let units = contents(ctx.dll(), edit)?.0.to_vec();
    let [low, high, ..] = lparam.to_le_bytes();
    let x = i64::from(i16::from_le_bytes([low, high]));
    let margin = origin(ctx, edit)?;
    let ends = ends(ctx, edit, &units)?;
    Ok(position(Along { x, margin }.from_text(), &ends))
}

/// Edit `edit` のマウスのメッセージ (WM_MOUSEMOVE・WM_LBUTTONDOWN・WM_LBUTTONUP)。
///
/// # 契約
/// - 拒む: Shift か Control を押したままの左のボタン、押したまま位置を動かすドラッグ、捕まえていない WM_LBUTTONUP、[`super::paint::plain_edit`] でない Edit なら `End`
/// - 後: モジュールの説明の動き @test(sake::guests editline::the_default_host_matches_windows)
pub(super) fn mouse(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    let unmeasured = || unsupported(API, User32Case::UnmeasuredControlMessage);
    let (_, selection) = contents(ctx.dll(), edit)?;
    let thread = ctx.at().thread;
    let captured = ctx.dll().desktop.capture == Some(edit);
    let steps = match message {
        crate::input::WM_LBUTTONDOWN => {
            if wparam & MK_SHIFT_OR_CONTROL != 0 {
                return Err(unmeasured());
            }
            let at = caret_at(ctx, edit, lparam)?;
            let focused = ctx.dll().queues.get(&thread).and_then(|queue| queue.focus.hwnd()) == Some(edit);
            // 最後のエラーは、フォーカスを移す前から 0 (Windows 実機 guest/editline.golden の click と press)。
            let mut steps = vec![Step::Succeed];
            if !focused {
                steps.push(Step::Focus(edit));
            }
            steps.push(Step::Effect(Effect::Caret { hwnd: edit, at }));
            if ctx.dll().windows.shown(edit) {
                steps.extend(super::paint::line_steps(ctx.dll(), edit)?);
            }
            steps.extend([Step::Effect(Effect::Capture { hwnd: edit, hold: Hold::Mouse }), Step::Succeed]);
            steps
        }
        crate::input::WM_LBUTTONUP if captured => vec![Step::Effect(Effect::Release(edit)), Step::tell(edit, Words { message: WM_CAPTURECHANGED, wparam: 0, lparam: 0 }), Step::Succeed],
        crate::input::WM_LBUTTONUP => return Err(unmeasured()),
        _ => {
            // 押したままの移動は、キャレットの位置が変わらなければ何もしない (選択を伸ばすドラッグは測っていない)。
            if captured && wparam & MK_LBUTTON != 0 && selection.ends() != {
                let at = caret_at(ctx, edit, lparam)?;
                (at, at)
            } {
                return Err(unmeasured());
            }
            return Ok(Reply::Return(TRUE));
        }
    };
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// Edit `edit` の選択を空にして、キャレットを `caret` に置く段 ([`Effect::Caret`])。壊れていれば何もしない。
///
/// # 契約
/// - 後: 選択が (`caret`, `caret`) @test(sake::guests editline::the_default_host_matches_windows)
pub(crate) fn set_caret(user: &mut User, edit: Hwnd, caret: u32) -> Result<(), End> {
    if user.window(edit.0).is_none() {
        return Ok(());
    }
    place_caret(user, edit, caret)
}

/// Shift か Control を押していれば断る (選択を伸ばすキーの組は測っていない)。
fn held_modifiers(ctx: &Ctx<'_, '_, User>) -> Result<(), End> {
    let held = ctx.dll().queues.get(&ctx.at().thread).is_some_and(|queue| queue.keys.down(VK_SHIFT) || queue.keys.down(VK_CONTROL));
    if held { Err(unsupported(API, User32Case::UnmeasuredControlMessage)) } else { Ok(()) }
}

/// Edit `edit` の EM_SETMARGINS: 左右の余白を `word` の下位の語と上位の語にする。
///
/// # 契約
/// - 拒む: 左右の両方 (`flags` が 3) の他、フォントから決める値 (0xFFFF)、画面に出した Edit なら `End`
/// - 後: 置いた余白を覚えて 0 @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) fn set_margins(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd, (flags, word): (u32, u32)) -> Result<Reply, End> {
    const BOTH: u32 = 3;
    let [a, b, c, d] = word.to_le_bytes();
    if flags != BOTH || [a, b] == [0xFF; 2] || [c, d] == [0xFF; 2] {
        return Err(unsupported(API, User32Case::UnmeasuredControlMessage));
    }
    if ctx.dll().windows.shown(edit) {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    }
    ctx.dll_mut().control_mut(edit).ok_or(state("余白を置く Edit が無い"))?.margins = Some(word);
    Ok(Reply::Return(0))
}

/// Edit `edit` の EM_GETMARGINS: 左の余白を下位の語、右の余白を上位の語にした値。
///
/// # 契約
/// - 拒む: [`super::paint::plain_edit`] でない Edit か、余白を測っていないフォントなら `End`
/// - 後: 上の値 @test(sake::guests editline::the_default_host_matches_windows)
pub(super) fn get_margins(ctx: &Ctx<'_, '_, User>, edit: Hwnd) -> Result<Reply, End> {
    contents(ctx.dll(), edit)?;
    let (left, right) = super::edit::margins(ctx, edit)?;
    Ok(Reply::Return(point_word(Point { x: left, y: right }).ok_or_else(|| unsupported(API, User32Case::UnmeasuredControlMessage))?))
}

/// Edit `edit` の EM_POSFROMCHAR: `index` 番目の文字の左上の、x を下位の語、y を上位の語にした値。
///
/// # 契約
/// - 拒む: 文字の外の位置、[`super::paint::plain_edit`] でない Edit なら `End`
/// - 後: 余白と、前の文字の幅の和が x、y は 0 @test(sake::guests editline::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — DC を作った後で止まる
pub(super) fn position_of(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd, index: u32) -> Result<Reply, End> {
    let unmeasured = || unsupported(API, User32Case::UnmeasuredControlMessage);
    let units = contents(ctx.dll(), edit)?.0.to_vec();
    let index = usize::try_from(index).ok().filter(|index| *index < units.len()).ok_or_else(unmeasured)?;
    let left = origin(ctx, edit)?;
    let before = match index.checked_sub(1) {
        Some(last) => *ends(ctx, edit, &units)?.get(last).ok_or(state("Edit の文字の位置"))?,
        None => 0,
    };
    let x = Along { x: before, margin: left }.in_client().ok_or_else(unmeasured)?;
    // 最後のエラーは 0 になる (Windows 実機 guest/editline.golden の edged)。
    ctx.set_last_error(sake::win::error::WinError::SUCCESS)?;
    Ok(Reply::Return(point_word(Point { x, y: 0 }).ok_or_else(unmeasured)?))
}

/// Edit `edit` の一文字目の左端。
fn origin(ctx: &Ctx<'_, '_, User>, edit: Hwnd) -> Result<i64, End> {
    let margin = super::edit::margins(ctx, edit)?.0;
    Ok(super::kind::frame(super::paint::control(ctx.dll(), edit)?.0.ex_style).origin(margin).x)
}
