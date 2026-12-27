//! CreateWindowExA で作る親の無い Static。

use sake_user32_core::template::Styles;
use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::{Reply, state};
use super::super::Role;
use super::super::frame::Placement;
use super::{Control, Kind, SystemClass};

/// CreateWindowExA で作る親の無い Static (クラス名 STATIC) を、作成のメッセージを送らずに作る。手続きは ControlProc の入口で、
/// 作る間のメッセージは Static の手続きが受けるのでゲストには届かない。`placement` は [`super::super::frame::placement`] が決めた形、
/// `style`・`ex_style` は渡した様式、`title` は題名の番地 (NULL は空)、`instance` はモジュール。
///
/// Windows 実機 (guest/ovlstatic.golden、体験版 c02c の Inno Setup の起動の部分と同じ作り方) で測った作り方: 様式 0 の重なる
/// Static は様式 WS_CAPTION | WS_CLIPSIBLINGS・拡張の様式 WS_EX_WINDOWEDGE になり、大きさ 0 は追う大きさの最小
/// (SM_CXMINTRACK・SM_CYMINTRACK) に広がり、クライアントの長方形は WM_NCCALCSIZE の既定の処理と同じ。題名を持ち、最後のエラーは 0 に
/// なり、題名の欄のある親の無いウィンドウとして WM_DWMNCRENDERINGCHANGED (1) を投函する。
///
/// # 契約
/// - 拒む: 様式・拡張の様式が 0 でないもの (Windows で測っていない)、プロセスで最初の GetSystemMetrics の準備が済んでいて
///   スレッドに他のウィンドウのあるもの (最後のエラーを測っていない)、長すぎる題名なら `End`。読めない題名は access violation
/// - 後: 生きた Static を作って最後のエラーを 0 にし、WM_DWMNCRENDERINGCHANGED を投函してハンドルを返す @test(sake::guests ovlstatic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 準備の印を付けるか、ウィンドウを作った後で最後のエラーを書くか投函する途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Placement, u32, u32, u32, u32) -> Result<Reply, End>)]
pub(crate) fn create_top_static(ctx: &mut Ctx<'_, '_, User>, placement: Placement, style: u32, ex_style: u32, title: u32, instance: u32) -> Result<Reply, End> {
    const API: &str = "CreateWindowExA";
    let at = ctx.at();
    if style != 0 || ex_style != 0 || !placement.overlapped {
        return Err(unsupported(API, User32Case::OtherTopStaticStyle));
    }
    let text = match super::messages::control_text(ctx, API, title)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let text = super::super::wintext::title(ctx, &text)?;
    let alone = !ctx.dll().windows.values().any(|window| window.thread == at.thread);
    if !ctx.dll_mut().local.metrics.first(API)? && !alone {
        return Err(unsupported(API, User32Case::TopStaticAmongWindows));
    }
    let insets = super::super::frame::insets(API, super::super::frame::era(API, ctx.core())?, Styles { style: placement.style, ex_style: placement.ex_style }, false)?;
    let window = super::super::frame::track(placement.rect, &super::super::frame::min_max(ctx.dll().desktop.screen(), insets)).ok_or(state("MINMAXINFO の大きさ"))?;
    let shape = super::super::dialog::Shape {
        class: SystemClass::Static, style: placement.style, ex_style: placement.ex_style, window, client: insets.client(window), text,
        family: super::super::Family::Top, role: Role::Control(Control::new(Kind::TextStatic, 0)),
    };
    let hwnd = super::super::dialog::insert(ctx, instance, shape)?;
    ctx.set_last_error(sake::win::error::WinError::SUCCESS)?;
    super::super::create::created_window(ctx, at.thread, hwnd)
}
