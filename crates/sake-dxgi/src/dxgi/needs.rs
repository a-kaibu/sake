//! dxgi と d3d11 が他の DLL とプロセス全体に頼むこと。自分の状態 ([`super::Dxgi`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake_user32::seq::Words;
use sake_user32::User;
use kome::Resource;

use sake::end::End;
use sake::guest::{PageLen, Va};
use sake::host::Shown;
use sake_raster::shown::Shaded;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::kernel32::vm::Origin;
use sake_user32::desktop::desktop_rect;
use sake::win::args::Hwnd;
use sake_user32::{Rect, place};
use kome::{ObjectId, SignalOp};
use sake::win::handles::{Handle, Object};

use core::fmt::Debug;

use sake::win::api::Dll;
use sake::win::callback::{Arg, Callback};
use sake::win::step::Keep;
use sake_d3d11_core::object::chain::fullscreen::Restore;
use sake_save::Save;

use super::Dxgi;

/// 画面の矩形 (user32 のデスクトップ)。
///
/// # 契約
/// - 後: (0, 0) から実行の設定の画面の大きさまで @test(sake::guests dxgifirst::the_default_host_matches_windows)
pub(super) const fn screen(ctx: &Ctx<'_, '_, Dxgi>) -> Rect {
    desktop_rect(ctx.under().gdi.windows.screen())
}

/// 写像できる資源の中身を置く `len` バイトの領域 (中身は 0) をゲストのメモリに確保する (kernel32 の仮想メモリ)。
///
/// # 契約
/// - 拒む: 確保の途中で止まれば `End`。場所か資源が無ければ `Ok(None)`
/// - 後: 確保した領域の先頭 (ページの先頭なので 16 の倍数) @test(sake::guests d3d11use::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, u32) -> Result<Option<Va>, End>)]
pub(crate) fn allocate_surface(ctx: &mut Ctx<'_, '_, Dxgi>, len: u32) -> Result<Option<Va>, End> {
    let Some(reserved) = PageLen::covering(len) else {
        return Ok(None);
    };
    let (win, env) = ctx.whole();
    match win.allocate(env, reserved, Origin::Surface)? {
        Ok(base) => Ok(Some(base)),
        Err(Resource::Mappings | Resource::BackingBytes) => Ok(None),
        Err(other) => Err(End::Limit(other)),
    }
}

/// ウィンドウが見えるかと、中の幅と高さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WindowFace {
    /// 隠れている。
    Hidden([u32; 2]),
    /// 見える。
    Shown([u32; 2]),
}

/// ウィンドウ `hwnd` の見え方 (user32 のウィンドウの表)。
///
/// # 契約
/// - 拒む: 今あるウィンドウでなければ `None`
/// - 後: 見えるかと、クライアントの幅と高さ @test(sake::guests d3d11swap::the_default_host_matches_windows)
pub(crate) fn window_face(ctx: &Ctx<'_, '_, Dxgi>, hwnd: Hwnd) -> Option<WindowFace> {
    let window = ctx.under().user.window(hwnd.0)?;
    let (width, height) = window.client().size();
    Some(if window.visible() { WindowFace::Shown([width, height]) } else { WindowFace::Hidden([width, height]) })
}

/// ウィンドウ `hwnd` の様式と拡張の様式と長方形。
///
/// # 契約
/// - 後: 無いウィンドウは `None` @test(sake::guests dxgiscreen::the_default_host_matches_windows)
pub(crate) fn window_shape(ctx: &Ctx<'_, '_, Dxgi>, hwnd: Hwnd) -> Option<Restore> {
    let window = ctx.under().user.window(hwnd.0)?;
    let rect = window.window;
    let (width, height) = rect.size();
    Some(Restore { style: window.style, ex_style: window.ex_style, rect: [rect.left, rect.top, width.cast_signed(), height.cast_signed()] })
}

/// 全画面の切り替えの user32 の入口 `name` を呼ぶ。
///
/// # 契約
/// - 拒む: 入口を呼べなければ `End`
/// - 後: 入口の呼び出し @test(sake::guests dxgiscreen::the_default_host_matches_windows)
pub(super) fn screen_entry<N: Save + Clone + Debug + 'static>(ctx: &mut Ctx<'_, '_, Dxgi>, name: &'static str, args: Vec<u32>, keep: Keep<N>) -> Result<Reply, End> {
    let target = ctx.entry_address(Dll::User32, name)?;
    Ok(Reply::Call(Callback { target, args: args.into_iter().map(Arg::Value).collect(), then: keep.then() }))
}

/// ウィンドウ `hwnd` の中を裏の面 `face` にしてホストへ見せる (gdi32 の面の表)。画素は塗らない。
///
/// # 契約
/// - 前: `face` はウィンドウの中の画素の数だけある @caller
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: ウィンドウの面が `face` で、ホストへの出力に足した @test(sake::guests d3d11swap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Hwnd, Shaded) -> Result<(), End>)]
pub(super) fn show_on_window(ctx: &mut Ctx<'_, '_, Dxgi>, hwnd: Hwnd, face: Shaded) -> Result<(), End> {
    let (_, desk, _, env) = ctx.layers();
    desk.show_face(env, hwnd, Shown::Shaded(Box::new(face)))
}

/// ウィンドウ `hwnd` の中を `size` (幅と高さ) にする (user32 の SetWindowPos の列)。
///
/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでないか、測っていない形なら `End`
/// - 後: 列を送り終えて S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Hwnd, [u32; _]) -> Result<Reply, End>)]
pub(super) fn resize_window(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, hwnd: Hwnd, size: [u32; 2]) -> Result<Reply, End> {
    place::fit_client(&mut ctx.on::<User>(), api, hwnd, size)
}

/// ハンドル `handle` の指す物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Named {
    /// イベントの合図。
    Event(ObjectId),
    /// イベントでない物。
    Other,
    /// 開いたハンドルでない。
    Nothing,
}

/// ハンドル `handle` の指す物 (kernel32 のハンドルの表)。
///
/// # 契約
/// - 後: イベントなら合図、他の物か、どの物でもないか @test(sake::guests dxginotify::the_default_host_matches_windows)
pub(super) fn named(ctx: &Ctx<'_, '_, Dxgi>, handle: Handle) -> Named {
    match ctx.core().handles.get(handle) {
        Some(Object::Event(event)) => Named::Event(event.object),
        Some(Object::Null | Object::Pipe(_) | Object::ConsoleOutput(_) | Object::File(_) | Object::Key(..) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Change(_) | Object::Port(_) | Object::Desktop | Object::Station | Object::Shared(_)) => Named::Other,
        None => Named::Nothing,
    }
}

/// イベントの合図を立てる。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 合図が立つ @test(sake::guests dxginotify::the_default_host_matches_windows)
pub(super) fn raise(ctx: &mut Ctx<'_, '_, Dxgi>, event: ObjectId) -> Result<(), End> {
    let (_, core, env) = ctx.parts();
    env.kernel.signal(core.process, event, SignalOp::Set(1))?;
    Ok(())
}

/// ウィンドウ `hwnd` の持ち主のスレッドへ、今の時刻とカーソルの位置で `message` (wParam・lParam は 0) を積む。
///
/// # 契約
/// - 拒む: 列に積めなければ `End`
/// - 後: ウィンドウがあれば持ち主の列に積んだ。無ければ何もしない @test(sake::guests dxginotify::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Hwnd, u32) -> Result<(), End>)]
pub(super) fn post_to_window(ctx: &mut Ctx<'_, '_, Dxgi>, hwnd: Hwnd, message: u32) -> Result<(), End> {
    let (_, desk, _, env) = ctx.layers();
    sake_user32::msg::post_to_window(&mut desk.user, env, hwnd, Words { message, wparam: 0, lparam: 0 })
}
