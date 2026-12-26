//! IDirect3DDevice9::Present と GetRasterStatus。

use sake::guest::Va;
use sake::win::args::{ComObject, Flags, Index};
use sake::win::args::Hwnd;
use super::adapter::DISPLAY_MODE;
use super::image::{Pixels, put_words};
use sake_d3d9_core::d3d9::present::FLIP;
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake_d3d9_core::common::beam::raster_status;
use sake::win::error::WinError;
use sake::win::state;

/// Present の頼み: 写す元の矩形、写す先の矩形、装置の窓に優先する窓、書き換えた領域。
pub(super) type Showing = [u32; 4];

/// IDirect3DDevice9::Present — 0 番のスワップチェーンを [`show`] で表へ出す。
///
/// # 契約
/// - 拒む: 装置でないか、[`show`] が拒めば `End`
/// - 後: 場面の中なら INVALIDCALL、他は [`show`] @test(sake::guests d3d9view::the_default_host_matches_windows) @test(sake::guests d3d9flip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 窓へ写す途中か、写した後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va, Va, Hwnd, Va)) -> Result<Reply, End>)]
pub(super) fn present(ctx: &mut Ctx<'_, '_, D3d9>, (this, from, to, over, region): (ComObject, Va, Va, Hwnd, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::Present";
    let device = ctx.dll().device(API, this.0)?;
    if device.state.scene {
        return Ok(Reply::Return(INVALIDCALL));
    }
    show(ctx, API, device.chain, [from.get(), to.get(), over.0, region.get()])
}

/// D3DPRESENT_DONOTWAIT。
const DO_NOT_WAIT: u32 = 1;

/// IDirect3DSwapChain9::Present — [`show`] で表へ出す。待たない旗でも、いつも直ちに出せる。装置の Present と違い、場面の中でも出す
/// (guest/d3d9chain.golden)。
///
/// # 契約
/// - 拒む: スワップチェーンでない、測っていない旗、[`show`] が拒めば `End`
/// - 後: [`show`] @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 窓へ写す途中か、写した後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va, Va, Hwnd, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn present_chain(ctx: &mut Ctx<'_, '_, D3d9>, (this, from, to, over, region, flags): (ComObject, Va, Va, Hwnd, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DSwapChain9::Present";
    ctx.dll().chain(API, this.0)?;
    if flags.0 & !DO_NOT_WAIT != 0 {
        return Err(unsupported(API, D3d9Case::PresentPart));
    }
    show(ctx, API, this.0, [from.get(), to.get(), over.0, region.get()])
}

/// スワップチェーン `this` の 0 番の裏の面を、窓のクライアント領域へ写す。
///
/// 実機 (guest/d3d9state.golden): COPY の裏の面は写した後も変わらない。
/// 裏の面が二つ以上のもの (guest/d3d9flip.golden) は [`rotate`] で画素を回す。
///
/// # 契約
/// - 拒む: スワップチェーンでない、NULL でない矩形・領域、無い窓、見えている窓の裏の面と大きさの違うクライアント領域、裏の面を回す順を測っていない FLIP なら `api` の `End`
/// - 後: D3D_OK で最後のエラーは 0、見えている窓 (渡した窓が NULL でなければその窓) のクライアント領域は 0 番の裏の面の色。裏の面が二つ以上なら画素を回す @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d9flip::the_default_host_matches_windows) @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 窓へ写す途中か、写した後で止まる
/// - 順序: 窓へ写してから画素を回し、最後のエラーを 0 にする
///
/// 篩型で絞らない: 引数はどの値でも (測っていない組は拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Showing) -> Result<Reply, End>)]
fn show(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, [from, to, over, region]: Showing) -> Result<Reply, End> {
    let chain = ctx.dll().chain(api, this)?;
    if (from, to, region) != (0, 0, 0) || chain.settled.swap == FLIP {
        return Err(unsupported(api, D3d9Case::PresentPart));
    }
    let back = chain.backs.first;
    // 渡した窓は装置の窓に優先する。
    let window = if over == 0 { chain.settled.window } else { over };
    if super::needs::visible(ctx, window).ok_or(unsupported(api, D3d9Case::WindowMissing))? {
        let image = ctx.dll().image(api, back)?;
        if super::needs::client_size(ctx, window) != Some((image.shape.width, image.shape.height)) {
            return Err(unsupported(api, D3d9Case::PresentStretch));
        }
        let Pixels::Host(drawing) = &image.pixels else {
            return Err(state("裏の面の画素がホストに無い"));
        };
        let shown = drawing.shown();
        super::needs::show_on_window(ctx, window, shown)?;
    }
    rotate(ctx.dll_mut(), api, this)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(D3D_OK))
}

/// スワップチェーン `this` の裏の面の画素を、表の面と共に一つ回す。
///
/// 実機 (guest/d3d9flip.golden): 裏の面が二つ以上の DISCARD は、Present の後、どの裏の面も一つ後の裏の面の画素を持ち、最後の
/// 裏の面は、今まで表に出ていた面の画素を持つ (初めの表の面は 0)。面のオブジェクトは変わらない。
///
/// # 契約
/// - 拒む: スワップチェーンでないか、裏の面が無ければ `End`
/// - 後: 裏の面が一つなら何も変えず、他は画素が一つずつ前へ回る @test(sake::guests d3d9flip::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 変えうる d3d — 途中まで回して止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, u32) -> Result<(), End>)]
fn rotate(d3d: &mut D3d9, api: &'static str, this: u32) -> Result<(), End> {
    let backs = &mut d3d.chain_mut(api, this)?.backs;
    let first = backs.first;
    let Some(mut flip) = backs.flip.take() else { return Ok(()) };
    let chain: Vec<u32> = std::iter::once(first).chain(flip.later.iter().copied()).collect();
    // 後ろから、一つ後の面の画素を受け取って自分の画素を前へ渡す。先頭の画素が表に残る。
    for back in chain.into_iter().rev() {
        std::mem::swap(&mut d3d.image_mut(api, back)?.pixels, &mut flip.front);
    }
    d3d.chain_mut(api, this)?.backs.flip = Some(flip);
    Ok(())
}

/// 今の時刻の走査線の位置を `out` に書く。
///
/// # 契約
/// - 拒む: 書けない出力先なら `api` の `End`
/// - 後: 今の時刻の [`raster_status`] で D3D_OK @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリに書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32) -> Result<Reply, End>)]
fn put_beam(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, out: u32) -> Result<Reply, End> {
    let words = raster_status(ctx.now().nanos(), DISPLAY_MODE).ok_or(sake::win::state("画面の更新の速さ"))?;
    put_words(ctx, api, out, &words)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetRasterStatus。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: `chain` が 0 なら [`put_beam`]、他は何も書かず INVALIDCALL。最後のエラーは変わらない @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_raster_status(ctx: &mut Ctx<'_, '_, D3d9>, (this, chain, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetRasterStatus";
    ctx.dll().device(API, this.0)?;
    if chain.0 == 0 { put_beam(ctx, API, out.get()) } else { Ok(Reply::Return(INVALIDCALL)) }
}

/// IDirect3DSwapChain9::GetRasterStatus。
///
/// # 契約
/// - 拒む: スワップチェーンでないか、書けない出力先なら `End`
/// - 後: [`put_beam`] @test(sake::guests d3d9chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_chain_raster_status(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DSwapChain9::GetRasterStatus";
    ctx.dll().chain(API, this.0)?;
    put_beam(ctx, API, out.get())
}
