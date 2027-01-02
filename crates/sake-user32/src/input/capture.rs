//! マウスの捕まえ: SetCapture・ReleaseCapture・GetCapture。
//!
//! SDL 1.2 はボタンを押すと SetCapture し、全て離すと ReleaseCapture する (guest/capture.golden)。
//! 捕まえたウィンドウはポインタがどこにあってもマウスのメッセージを受け、当たりもカーソルも
//! 確かめない ([`crate::input::Kind::Mouse`] の `captured`)。ただしボタンを押していなければ、このアプリの
//! どのウィンドウの上でもない所の動きは届かない。捕まえていたウィンドウには、同じウィンドウを捕まえ直しても
//! WM_CAPTURECHANGED (0、新しく捕まえたウィンドウ) を送る。捕まえが替わると、カーソルの位置の WM_MOUSEMOVE を
//! 新しい宛先へ積む (Windows 実機: ReleaseCapture の後でカーソルの下のウィンドウが受ける)。

use crate::seq::Words;
use sake_user32_core::capture::{Capturing, Recaptured, ReleaseCapture, SetCapture, View, get_capture};
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use core::fmt::Debug;
use sake_num::{Absent, OrAbsent};
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::args::Hwnd;
use sake::win::env::Env;
use crate::seq::{self, Done, Hold, Send, Step};
use sake::end::End;
use sake::win::api::Api;
use sake::win::state;

/// マウスの捕まえの関数。
pub static APIS: [Api; 3] = [
    row!(User32, "SetCapture", step(capturing) SetCapture),
    row!(User32, "ReleaseCapture", step(capturing) ReleaseCapture),
    row!(User32, "GetCapture", pure(captured) get_capture),
];

/// WM_CAPTURECHANGED。
use sake_user32_core::wm::WM_CAPTURECHANGED;

fn capturing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Capturing<'a> {
    let thread = ctx.thread();
    let User { windows, desktop, .. } = ctx.dll_mut();
    Capturing { windows, capture: &mut desktop.capture, thread }
}

impl Carry<User> for Recaptured {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let at = ctx.at();
        let (user, _, env) = ctx.parts();
        crate::input::late::later(user, env)?;
        match self.lost {
            Some(lost) => {
                let lparam = self.next.map(|hwnd| hwnd.0).absent(Absent::Unset, 0);
                let send = Send::values(lost, Words { message: WM_CAPTURECHANGED, wparam: 0, lparam });
                seq::run(ctx, at.thread, vec![Step::Send(send)], Done::Value(self.value)).map(Carried::Later)
            }
            None => Ok(Carried::Now((), keep)),
        }
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("捕まえの知らせは手順で戻る"))
    }
}

fn captured(ctx: &Ctx<'_, '_, User>) -> View {
    View { capture: ctx.dll().desktop.capture }
}

/// ボタンのコントロールがマウスを捕まえる ([`Effect::Capture`](crate::seq::Effect))。
///
/// # 契約
/// - 後: 捕まえるウィンドウを `hwnd` にし、コントロールがあれば押し方を覚える @test(sake::guests dlgspy::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut User, Hwnd, Hold))]
pub(super) fn hold(user: &mut User, hwnd: Hwnd, hold: Hold) {
    user.desktop.capture = Some(hwnd);
    if let Some(control) = user.control_mut(hwnd) {
        control.hold = Some(hold);
    }
}

/// ボタンのコントロールが捕まえをやめる ([`Effect::Release`](crate::seq::Effect))。
///
/// # 契約
/// - 拒む: [`super::late::later`] の拒むもの
/// - 後: コントロールがあれば押し方を忘れ、`hwnd` が捕まえていれば捕まえをやめて動きを覚える @test(sake::guests dlgspy::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut User, &mut Env, Hwnd) -> Result<(), End>)]
pub(crate) fn release(user: &mut User, env: &mut Env<'_>, hwnd: Hwnd) -> Result<(), End> {
    if let Some(control) = user.control_mut(hwnd) {
        control.hold = None;
    }
    if user.desktop.capture == Some(hwnd) {
        user.desktop.capture = None;
        super::late::later(user, env)?;
    }
    Ok(())
}
