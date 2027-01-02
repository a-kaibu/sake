//! 他のアプリが前面のとき、隠れた枠のある窓を大きさを変えて見せる形。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use sake::win::ctx::Ctx;

use crate::cases::User32Case;
use crate::seq::{self, Check, Done, Effect, Param, Step};
use sake_user32_core::insets;
use crate::{Hwnd, User};
use super::{sending, changing, WM_NCCALCSIZE, WM_NCPAINT, WM_ERASEBKGND, WM_WINDOWPOSCHANGED, OTHER_APP_WINDOW, SWP_CALC, SWP_PLACED, SWP_NOMOVE, SWP_NOCOPYBITS, SWP_SHOWWINDOW};

/// `given` を移す先 (今の左上と `size`) にして、見せて前面にせずに活性にする。
///
/// # 契約
/// - 拒む: 窓が無ければ `End`
/// - 後: 移す先を覚えて Windows と同じ順の列を始め、TRUE @test(sake::translated guest::sdlwindow::the_translated_run_matches_windows)
/// - 順序: 移す先を覚えてから列を始める
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4], sake_geom::Size<i32>) -> Result<Reply, End>)]
pub(super) fn show_behind(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, given: [i32; 4], size: sake_geom::Size<i32>) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let at = ctx.at();
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let origin = window.window;
    let target = insets::placed(sake_geom::Point { x: origin.left, y: origin.top }, size);
    ctx.dll_mut().placing.insert(handle, target);
    let send = |message, wparam, lparam, check| sending(handle, message, wparam, lparam, check);
    let mut steps = vec![
        changing(handle, given, SWP_NOMOVE | SWP_NOCOPYBITS | SWP_SHOWWINDOW),
        send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_CALC }, Check::CalcSize(handle)),
        Step::Effect(Effect::Show(handle)),
    ];
    steps.extend(crate::input::activated_steps(handle, crate::input::Place::Behind, crate::input::Focused::Settled));
    steps.extend([
        send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
        send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: SWP_PLACED }, Check::Nothing),
        Step::Effect(Effect::Arranged),
    ]);
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}
