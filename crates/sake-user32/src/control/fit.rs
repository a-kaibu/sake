//! ComboBox の欄の大きさ: WM_SETFONT で欄を書体の高さに合わせ、項目の高さと一覧の長方形の問いに答える
//! (Windows 実機 guest/combomake.golden)。

use sake_user32_core::control::combofit::{self, Drop, ItemQuery, Nested};
use sake_user32_core::control::messages::{CB_GETDROPPEDCONTROLRECT, CB_GETITEMHEIGHT};
use sake_user32_core::dialog::layout::{ComboEdit, combo_edit};
use sake_user32_core::shapes::heightened;
use sake_user32_core::template::Styles;

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, state};

use super::super::place::MOVE_FLAGS;
use super::super::seq::{self, Done};
use super::{Kind, set_font};
use crate::cases::User32Case;
use crate::{Hwnd, Role, User};

const API: &str = "ControlProc";

/// WM_SETFONT: 欄と中の Edit が書体を覚え、欄の高さを書体に合わせて Edit を置き直す。
///
/// # 契約
/// - 拒む: 描き直しを頼んだ見えるコンボボックスと、高さが変わる見えるコンボボックスは `VisibleControlRepaint`、測れない書体は `End`
/// - 後: 1。高さが変われば最後のエラーは ERROR_ACCESS_DENIED @test(sake::guests combomake::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書体を覚えた後で止まる
pub(super) fn font(ctx: &mut Ctx<'_, '_, User>, combo: Hwnd, edit: Hwnd, (font, redraw): (u32, u32)) -> Result<Reply, End> {
    let shown = ctx.dll().windows.shown(combo);
    if redraw != 0 && shown {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    }
    let (window, style, ex_style) = ctx.dll().window(combo.0).map(|window| (window.window, window.style, window.ex_style)).ok_or(state("コンボボックスが無い"))?;
    let height = combofit::field_height(super::super::needs::font_height(ctx, API, font)?);
    let target = heightened(window, height);
    if target != window && shown {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    }
    set_font(ctx, combo, font)?;
    set_font(ctx, edit, font)?;
    if target == window {
        return Ok(Reply::Return(1));
    }
    let mut steps = crate::child::shift::heighten(ctx, combo, height)?;
    let ComboEdit { at, .. } = combo_edit(Styles { style, ex_style }, target);
    steps.extend(crate::child::shift::moving(ctx, edit, combofit::placed_from(Nested { outer: target, inner: at }), MOVE_FLAGS, at));
    ctx.set_last_error(WinError::ACCESS_DENIED)?;
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(1))
}

/// CB_GETITEMHEIGHT と CB_GETDROPPEDCONTROLRECT。
///
/// # 契約
/// - 拒む: コンボボックスでなければ内部の不変条件の違反、測っていない番号は `UnmeasuredControlMessage`
/// - 後: 項目の高さか、`lparam` に一覧まで含む画面の長方形を書いて 1 @test(sake::guests combomake::the_default_host_matches_windows)
pub(super) fn query(ctx: &mut Ctx<'_, '_, User>, combo: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    let window = ctx.dll().window(combo.0).ok_or(state("コンボボックスが無い"))?.window;
    let Some(Role::Control(control)) = ctx.dll_mut().roles.of_mut(combo) else {
        return Err(state("コンボボックスが無い"));
    };
    let Kind::ComboBox { list, dropped } = &control.kind else {
        return Err(state("コンボボックスでない"));
    };
    let (count, requested) = (list.count(), *dropped);
    match message {
        CB_GETITEMHEIGHT => {
            let count = count.ok_or(state("コンボボックスの項目の数が 32 ビットを超えた"))?;
            let query = ItemQuery { window, which: wparam, count };
            let height = combofit::item_height(query).ok_or_else(|| unsupported(API, User32Case::UnmeasuredControlMessage))?;
            Ok(Reply::Return(height.cast_unsigned()))
        }
        CB_GETDROPPEDCONTROLRECT => {
            let initial = combofit::field_height(super::super::needs::font_height(ctx, API, 0)?);
            let rect = combofit::dropped_rect(Drop { window, requested, initial });
            let at = ctx.at();
            crate::frame::write_rect(ctx, at, lparam, rect, 1)
        }
        _ => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    }
}
