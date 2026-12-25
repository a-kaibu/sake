//! d2d1 が他の DLL に頼むこと。d2d1 の処理の関数が自分の状態 ([`super::D2d1`]) の外へ手を伸ばすのは、ここの関数を通すときだけ
//!。

use super::D2d1;
use crate::end::End;
use crate::win::Reply;
use crate::win::args::ComObject;
use crate::win::ctx::Ctx;
use crate::win::dxgi::object::{self, Id};
use crate::win::dxgi::{Dxgi, private};
use crate::win::state;
use crate::win::user32::Hwnd;

/// ウィンドウ `hwnd` のクライアント領域の大きさ (user32 のウィンドウの表)。無ければ `None`。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `None`
/// - 後: 今あるウィンドウのクライアント領域の幅と高さ @test(sake::guests d2dtarget::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn client_size(ctx: &Ctx<'_, '_, D2d1>, hwnd: u32) -> Option<[u32; 2]> {
    let (width, height) = ctx.view().shared.user32.window(hwnd)?.client.size();
    Some([width, height])
}

/// ウィンドウ `hwnd` があって見えているか。
///
/// # 契約
/// - 後: 今ある、見えているウィンドウなら `true` @test(sake::guests d2dtarget::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn window_shown(ctx: &Ctx<'_, '_, D2d1>, hwnd: u32) -> bool {
    ctx.view().shared.user32.window(hwnd).is_some_and(|window| window.visible)
}

/// ウィンドウ `hwnd` のクライアント領域の画素を `pixels` にしてホストへ見せる。
///
/// # 契約
/// - 前: `pixels` はクライアント領域の大きさの、青・緑・赤・0 の並び @caller
/// - 拒む: ウィンドウが無ければ `End`
/// - 後: 見えていれば面は `pixels`。見えていなければ何も変わらない @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を書き換えた後でホストへ見せる途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, Vec<u8>) -> Result<(), End>)]
pub(super) fn show_on_window(ctx: &mut Ctx<'_, '_, D2d1>, hwnd: u32, pixels: Vec<u8>) -> Result<(), End> {
    if !ctx.view().shared.user32.window(hwnd).ok_or(state("画素を見せるウィンドウが無い"))?.visible {
        return Ok(());
    }
    let (win, env) = ctx.whole();
    crate::win::user32::paint::draw_over(&mut win.shared.user32, env, Hwnd(hwnd), |surface| {
        *surface = pixels;
        Ok(())
    })
}

/// Direct3D 11 の側の文脈。
fn beside<'c, 'e>(ctx: &'c mut Ctx<'_, 'e, D2d1>) -> Ctx<'c, 'e, Dxgi> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    Ctx::new(win, env, at)
}

/// Direct2D と分け合える Direct3D 11 の装置 `device` の番号 (dxgi のオブジェクトの表)。
///
/// # 契約
/// - 拒む: Direct3D 11 の装置のポインタでなければ `End`。D3D11_CREATE_DEVICE_BGRA_SUPPORT の無い装置は `Ok(None)`
/// - 後: 装置の番号 @test(sake::guests d2ddevice::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, ComObject) -> Result<Option<Id>, End>)]
pub(super) fn shared_device(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, device: ComObject) -> Result<Option<Id>, End> {
    let beside = beside(ctx);
    let (id, device) = beside.dll().device(api, device.0)?;
    Ok(device.draws_bgra().then_some(id))
}

/// Direct3D 11 の装置 `device` の参照を一つ増やす。
///
/// # 契約
/// - 拒む: 数があふれれば `End`
/// - 後: 見せる参照が一つ多い @test(sake::guests d2ddevice::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 持ち主の数を増やした後であふれる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Id) -> Result<(), End>)]
pub(super) fn keep_device(ctx: &mut Ctx<'_, '_, D2d1>, device: Id) -> Result<(), End> {
    beside(ctx).dll_mut().retain(device).map(drop)
}

/// [`keep_device`] で増やした参照を返す。
///
/// # 契約
/// - 拒む: 装置が無いか、面を返せなければ `End`
/// - 後: 見せる参照が一つ少ない。最後の参照なら装置は無い @test(sake::guests d2ddevice::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを外した後で区画を返す途中で止まる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Id) -> Result<(), End>)]
pub(super) fn return_device(ctx: &mut Ctx<'_, '_, D2d1>, device: Id) -> Result<(), End> {
    object::release(&mut beside(ctx), device).map(drop)
}

/// 処理の関数の後始末: 消えた Direct3D 11 の装置に付いていたゲストのオブジェクトを放してから、`reply` を返す。
///
/// # 契約
/// - 拒む: 値を返さない関数が装置を消したなら `End`
/// - 後: 放す物が無ければ `reply` のまま
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 放す途中で止まる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Reply) -> Result<Reply, End>)]
pub(in crate::win) fn settle(ctx: &mut Ctx<'_, '_, D2d1>, reply: Reply) -> Result<Reply, End> {
    private::settle(&mut beside(ctx), reply)
}
