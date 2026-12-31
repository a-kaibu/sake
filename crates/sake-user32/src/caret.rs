//! 文字の挿入点 (user32 の `CreateCaret`・`SetCaretPos`・`GetCaretPos`・`HideCaret`・`ShowCaret`・`DestroyCaret`)。
//!
//! 挿入点はメッセージの列 (スレッド) に一つで、作り直すと前のものに替わる。位置はスレッドが覚え、壊しても作り直しても変わらない (Windows 実機
//! guest/caret.golden の destroy.hidden と create の後の位置)。見せる ShowCaret は無いので、画面には何も描かない。



use sake::end::End;
use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;
use crate::User;
use sake_user32_core::caret::{Own, destroy_caret, set_caret_pos};
use sake_user32_core::caret::calls::{self, BitmapSize, Blinking, ControlPosition, CreateCaret, GetCaretPos, SetCaretShown};
use sake_user32_core::stray::Strays;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest as Caller, Keep};
use sake_geom::Size;
use sake_save::Save;
use core::fmt::Debug;

/// 挿入点の関数。
pub static APIS: [Api; 6] = [
    row!(User32, "CreateCaret", step(calling) CreateCaret),
    row!(User32, "SetCaretPos", pure(guest_caret) set_caret_pos),
    row!(User32, "GetCaretPos", narrow step(calling) GetCaretPos, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "HideCaret", step(calling) SetCaretShown<false>),
    row!(User32, "ShowCaret", step(calling) SetCaretShown<true>),
    row!(User32, "DestroyCaret", pure(guest_caret) destroy_caret),
];

/// `SetCaretPos`・`DestroyCaret` の借りる状態。
fn guest_caret<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Own<'a> {
    let thread = ctx.thread();
    let user = ctx.dll_mut();
    Own { controlled: user.blinks.contains_key(&thread), carets: &mut user.carets, thread }
}

/// `CreateCaret`・`GetCaretPos`・`HideCaret`・`ShowCaret` の借りる状態。
fn calling<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> calls::View<'a> {
    let process = ctx.process();
    let thread = ctx.thread();
    let (user, _, _, env) = ctx.layers();
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    let controlled = user.blinks.contains_key(&thread);
    calls::View { carets: &mut user.carets, thread, controlled, windows: &user.windows, strays, guest: Caller::new(env, process) }
}

impl Carry<User> for BitmapSize {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Option<Size<u32>>, N>, End> {
        let size = super::needs::bitmap_size(ctx, Hgdi(self.0)).map(|(width, height)| Size { width, height });
        Ok(Carried::Now(size, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<Size<u32>>, End> {
        Err(state("その場で済むビットマップの大きさの尋ねに、済んだ知らせが届いた"))
    }
}

impl Carry<User> for ControlPosition {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Option<(i64, i64)>, N>, End> {
        let position = crate::control::caret::position(ctx)?;
        Ok(Carried::Now(position, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<(i64, i64)>, End> {
        Err(state("その場で済むキャレットの位置の尋ねに、済んだ知らせが届いた"))
    }
}

impl Carry<User> for Blinking {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<bool, N>, End> {
        let handled = if self.show { crate::control::caret::show(ctx, self.hwnd)? } else { crate::control::caret::hide(ctx, self.hwnd)? };
        Ok(Carried::Now(handled, keep))
    }

    fn received(_: Arrived<'_>) -> Result<bool, End> {
        Err(state("その場で済むキャレットを隠す尋ねに、済んだ知らせが届いた"))
    }
}
