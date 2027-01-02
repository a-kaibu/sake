//! 視覚スタイルの指定 (uxtheme の `SetWindowTheme`)。処理は [`sake_user32_core::theme`]。
//!
//! ウィンドウを持つ user32 の状態を使うので、uxtheme の二つ目の葉の DLL としてここに定める。

use std::fmt::Debug;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::Api;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_save::Save;
use sake_user32_core::theme::{CHANGED, Changed, SetWindowTheme, View, WM_THEMECHANGED};

use crate::User;
use crate::api::procedure_args;
use crate::defproc::{WM_STYLECHANGED, WM_STYLECHANGING};

sake::win::leaf::leaf!(Uxtheme);

/// この葉の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// 視覚スタイルの指定の関数。
static APIS: [Api; 1] = [row!(Uxtheme, "SetWindowTheme", step(theming) SetWindowTheme, crate::frame::FirstUse::SIZED)];

/// SetWindowTheme の借りる状態。
fn theming<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let (user, _, _, env) = ctx.layers();
    View { windows: &user.windows, props: &mut user.props, thread, guest: Guest::new(env, process) }
}

impl Carry<User> for Changed {
    fn carry<N: Save + Clone + Debug + 'static>(self, _: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let args = procedure_args(self.hwnd, WM_THEMECHANGED, Arg::Value(CHANGED.0), Arg::Value(CHANGED.1));
        Ok(Carried::Later(Reply::Call(Callback { target: self.target, args, then: keep.then() })))
    }

    fn received(arrived: Arrived<'_>) -> Result<(), End> {
        arrived.result().map(drop)
    }
}

/// `message` の引数を [`widened`] が直すことがあるか。
///
/// # 契約
/// - 後: 偽のメッセージの引数は [`widened`] を通しても変わらない @test(only_the_listed_messages_are_rewritten)
#[must_use]
pub const fn rewritten(message: u32) -> bool {
    matches!(message, WM_STYLECHANGING | WM_STYLECHANGED | WM_THEMECHANGED)
}

/// ウィンドウの手続きの引数 `args` (ウィンドウ、`message`、WPARAM、LPARAM) を、x64 の手続きへ user32 と同じに広げる形にする。
///
/// # 契約
/// - 後: WM_STYLECHANGING・WM_STYLECHANGED の負の WPARAM は符号を広げる形 @test(sake::guests restylechild::the_default_host_matches_windows)。WM_THEMECHANGED の WPARAM の -1 は符号を広げ、LPARAM の 0x80000001 は 0 で広げる形。他はそのまま @test(sake::guests x64wintheme::the_default_host_matches_windows)
#[must_use]
pub fn widened(message: u32, mut args: Vec<Arg>) -> Vec<Arg> {
    if matches!(message, WM_STYLECHANGING | WM_STYLECHANGED) {
        // GWL_STYLE・GWL_EXSTYLE は負の番号で、x64 の手続きには符号を広げて渡る (guest/x64restylechild.golden の high)。
        if let Some(wparam) = args.get_mut(2)
            && let Arg::Value(index @ 0x8000_0000..) = *wparam
        {
            *wparam = Arg::Signed(index);
        }
        return args;
    }
    if message != WM_THEMECHANGED {
        return args;
    }
    if let Some(wparam @ Arg::Value(u32::MAX)) = args.get_mut(2) {
        *wparam = Arg::Signed(u32::MAX);
    }
    if let Some(lparam @ Arg::Signed(0x8000_0001)) = args.get_mut(3) {
        *lparam = Arg::Value(0x8000_0001);
    }
    args
}

#[cfg(test)]
mod tests;
