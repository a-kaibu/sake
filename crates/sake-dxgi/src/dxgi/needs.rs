//! dxgi と d3d11 が他の DLL とプロセス全体に頼むこと。自分の状態 ([`super::Dxgi`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake_user32::User;
use kome::Resource;

use sake::end::End;
use sake::guest::{PageLen, Va};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use sake::win::kernel32::vm::Origin;
use sake::win::state;
use sake_user32::desktop::desktop_rect;
use sake::win::args::Hwnd;
use sake_user32::{Rect, place};
use kome::{ObjectId, SignalOp};
use sake::win::handles::{Handle, Object};

use super::Dxgi;

/// 画面の矩形 (user32 のデスクトップ)。
///
/// # 契約
/// - 後: (0, 0) から実行の設定の画面の大きさまで @test(sake::guests dxgifirst::the_default_host_matches_windows)
///
/// 篩型で絞らない: 状態の値を返すだけ
pub(super) const fn screen(ctx: &Ctx<'_, '_, Dxgi>) -> Rect {
    desktop_rect(ctx.under().gdi.windows.screen())
}

/// 写像できる資源の中身を置く `len` バイトの領域 (中身は 0) をゲストのメモリに確保する (kernel32 の仮想メモリ)。
///
/// # 契約
/// - 拒む: 確保の途中で止まれば `End`。場所か資源が無ければ `Ok(None)`
/// - 後: 確保した領域の先頭 (ページの先頭なので 16 の倍数) @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保する途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (確保するだけ)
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

/// [`allocate_surface`] で確保した領域を返す。
///
/// # 契約
/// - 前: `base` は [`allocate_surface`] の領域の先頭 @caller
/// - 拒む: 返せなければ `End`
/// - 後: 領域が無い @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 返す途中で止まる
pub(crate) fn release_surface(ctx: &mut Ctx<'_, '_, Dxgi>, base: Va) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.release(env, base)
}

/// 写像できる資源の領域 `base` の `offset` から `len` バイト (ゲストが領域の保護を変えていれば読めない)。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: 領域のバイト列 @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 位置はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Va, u32, u32) -> Result<Vec<u8>, End>)]
pub(crate) fn read_surface(ctx: &mut Ctx<'_, '_, Dxgi>, base: Va, offset: u32, len: u32) -> Result<Vec<u8>, End> {
    let addr = base.get().checked_add(offset).ok_or(state("資源の中身の位置"))?;
    let len = usize::try_from(len).map_err(|_| state("資源の中身の長さ"))?;
    abi::read_vec(ctx.process(), ctx.env(), Va::new(addr), len).or_unsupported("ID3D11DeviceContext", D3d11Case::BadPointer)
}

/// 写像できる資源の領域 `base` の `offset` から `bytes` を書く。
///
/// # 契約
/// - 拒む: 書けなければ `End`
/// - 後: 領域の `offset` からが `bytes` @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Va, u32, &[u8]) -> Result<(), End>)]
pub(crate) fn write_surface(ctx: &mut Ctx<'_, '_, Dxgi>, base: Va, offset: u32, bytes: &[u8]) -> Result<(), End> {
    let addr = base.get().checked_add(offset).ok_or(state("資源の中身の位置"))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(addr), bytes).or_unsupported("ID3D11DeviceContext", D3d11Case::BadPointer)
}

/// ウィンドウが見えるかと、中の幅と高さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WindowFace {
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
/// - 失敗: 何も変えない
pub(super) fn window_face(ctx: &Ctx<'_, '_, Dxgi>, hwnd: Hwnd) -> Option<WindowFace> {
    let window = ctx.under().user.window(hwnd.0)?;
    let (width, height) = window.client().size();
    Some(if window.visible() { WindowFace::Shown([width, height]) } else { WindowFace::Hidden([width, height]) })
}

/// ウィンドウ `hwnd` の中を画素 `pixels` (青・緑・赤・0) にしてホストへ見せる (gdi32 の面の表)。
///
/// # 契約
/// - 前: `pixels` はウィンドウの中の画素の数だけある @caller
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: ウィンドウの面が `pixels` で、ホストへの出力に足した @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を変えた後、ホストへの出力に足せずに止まる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Hwnd, Vec<u8>) -> Result<(), End>)]
pub(super) fn show_on_window(ctx: &mut Ctx<'_, '_, Dxgi>, hwnd: Hwnd, pixels: Vec<u8>) -> Result<(), End> {
    let (_, desk, _, env) = ctx.layers();
    desk.gdi.windows.draw_over(env, hwnd, |surface| {
        *surface = pixels;
        Ok(())
    })
}

/// ウィンドウ `hwnd` の中を `size` (幅と高さ) にする (user32 の SetWindowPos の列)。
///
/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでないか、測っていない形なら `End`
/// - 後: 列を送り終えて S_OK @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 寸法はどの値でも (受け取って処理するだけ)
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
/// - 失敗: 何も変えない
pub(super) fn named(ctx: &Ctx<'_, '_, Dxgi>, handle: Handle) -> Named {
    match ctx.core().handles.get(handle) {
        Some(Object::Event(event)) => Named::Event(event.object),
        Some(Object::Null | Object::Pipe(_) | Object::ConsoleOutput(_) | Object::File(_) | Object::Key(..) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_) | Object::Desktop | Object::Station) => Named::Other,
        None => Named::Nothing,
    }
}

/// イベントの合図を立てる。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 合図が立つ @test(sake::guests dxginotify::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: どの合図でも (kome が確かめる)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を作る途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (積むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Hwnd, u32) -> Result<(), End>)]
pub(super) fn post_to_window(ctx: &mut Ctx<'_, '_, Dxgi>, hwnd: Hwnd, message: u32) -> Result<(), End> {
    let (_, desk, _, env) = ctx.layers();
    sake_user32::msg::post_to_window(&mut desk.user, env, hwnd, (message, 0, 0))
}
