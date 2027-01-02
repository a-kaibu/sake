//! ウィンドウの値と追加のバイトを読み書きする関数: GetWindowLongA・GetWindowLongW・SetWindowLongA・SetWindowLongW と、x64 の DLL だけの
//! GetWindowLongPtrA・GetWindowLongPtrW・SetWindowLongPtrA・SetWindowLongPtrW。

use sake_winapi::args::{Ansi, Wide};
use core::fmt::Debug;

use sake_user32_core::callproc::{Call, CallView};
use sake::win::Reply;
use sake::win::callback::{Arg, Callback};
use sake::end::End;
use sake::win::api::{Api, Dll};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_user32_core::longs::get::{self, EditProcedure};
use sake_user32_core::longs::set::{self, Described, LongAsk};
use sake_user32_core::stray::Strays;

use super::{Encoding, Hwnd, User, desktop};

/// 実装している関数。
pub static APIS: [Api; 8] = [
    row!(User32, "GetWindowLongA", step(reading) get::GetWindowLong<Ansi>),
    row!(User32, "GetWindowLongW", step(reading) get::GetWindowLong<Wide>, crate::frame::FirstUse::SIZED),
    row!(User32, "SetWindowLongA", step(writing) set::SetLong<Ansi>),
    row!(User32, "SetWindowLongW", step(writing) set::SetLong<Wide>, crate::frame::FirstUse::SIZED),
    row!(User32, "GetWindowLongPtrA", wide step(reading) get::GetWindowLongPtr<Ansi>),
    row!(User32, "GetWindowLongPtrW", wide step(reading) get::GetWindowLongPtr<Wide>, crate::frame::FirstUse::SIZED),
    row!(User32, "SetWindowLongPtrA", wide step(writing) set::SetLongPtr<Ansi>),
    row!(User32, "SetWindowLongPtrW", wide step(writing) set::SetLongPtr<Wide>, crate::frame::FirstUse::SIZED),
];

/// 読む関数の借りる状態。
fn reading<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> get::View<'a> {
    let thread = ctx.thread();
    let user: &User = ctx.dll();
    get::View {
        windows: &user.windows,
        words: &user.words,
        menus: &user.bars,
        facts: user,
        strays: Strays { combo: &user.inherited, ime: &user.ime_windows },
        ime: &user.ime_windows,
        thread,
        desktop: Hwnd(desktop::DESKTOP),
    }
}

impl get::Facts for User {
    fn encoding(&self, hwnd: Hwnd) -> Option<Encoding> {
        User::encoding(self, hwnd)
    }

    fn control(&self, hwnd: Hwnd) -> bool {
        matches!(self.roles.of(hwnd), super::Role::Control(_))
    }

    fn own_edit(&self, hwnd: Hwnd) -> bool {
        super::control::edit::own_edit(self, hwnd)
    }
}

impl Carry<User> for EditProcedure {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(Carried::Now(crate::needs::api_gate(ctx, Dll::Sakeuser32, "EditProcA")?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("その場で済む入口の番地の頼みに、済んだ知らせが届いた"))
    }
}

/// 書く関数の借りる状態。
fn writing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> set::View<'a> {
    let user = ctx.dll_mut();
    set::View { windows: &mut user.windows, words: &mut user.words, strays: Strays { combo: &user.inherited, ime: &user.ime_windows } }
}

impl Carry<User> for LongAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Described, N>, End> {
        let api = keep.api();
        match self {
            Self::Describe(hwnd) => {
                let role = ctx.dll().roles.of(hwnd);
                let described = Described { encoding: ctx.dll().encoding(hwnd), control: matches!(role, super::Role::Control(_)), guest: role.guest_class() };
                Ok(Carried::Now(described, keep))
            }
            Self::Style(hwnd, value, reach) => super::place::style::set_style(ctx, api, hwnd, (value, reach)).map(Carried::Later),
            Self::ExStyle(hwnd, value) => super::place::style::set_ex_style(ctx, api, hwnd, value).map(Carried::Later),
        }
    }

    fn received(_: Arrived<'_>) -> Result<Described, End> {
        Err(state("その場で済むか列で終わる頼みに、済んだ知らせが届いた"))
    }
}

/// CallWindowProc の借りる状態。
pub(crate) fn calling<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> CallView<'a> {
    let user: &User = ctx.dll();
    CallView { classes: &user.local.classes, windows: &user.windows, roles: user }
}

impl Carry<User> for Call {
    fn carry<N: Save + Clone + Debug + 'static>(self, _: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let args = crate::api::procedure_args(self.hwnd, self.message, Arg::Value(self.wparam), Arg::Value(self.lparam));
        Ok(Carried::Later(Reply::Call(Callback { target: self.target, args, then: keep.then() })))
    }

    fn received(arrived: Arrived<'_>) -> Result<u32, End> {
        arrived.result()
    }
}
