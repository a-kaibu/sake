//! IDirect3DDevice9::Present と GetRasterStatus。

use super::adapter::DISPLAY_MODE;
use super::image::{Pixels, put_words};
use super::{D3D_OK, D3d9, INVALIDCALL};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::d3d::beam::beam;
use crate::win::error::WinError;
use crate::win::state;

/// IDirect3DDevice9::Present — 裏の面を装置の窓のクライアント領域へ写す。
///
/// 実機 (guest/d3d9state.golden): 場面の中では D3DERR_INVALIDCALL。COPY の装置の裏の面は写した後も変わらない。
///
/// # 契約
/// - 拒む: 装置でない、NULL でない矩形・領域、裏の面が一つでない装置、無い窓、裏の面と大きさの違うクライアント領域なら `End`
/// - 後: 場面の中なら INVALIDCALL。他は D3D_OK で最後のエラーは 0、見えている窓 (`over` が NULL でなければその窓) のクライアント領域は裏の面の色 @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 窓へ写す途中か、写した後で止まる
/// - 順序: 窓へ写してから最後のエラーを 0 にする
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn present(ctx: &mut Ctx<'_, '_, D3d9>, (this, from, to, over, region): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::Present";
    let device = ctx.dll().device(API, this)?;
    if device.state.scene {
        return Ok(Reply::Return(INVALIDCALL));
    }
    if (from, to, region) != (0, 0, 0) {
        return Err(unsupported(API, D3d9Case::PresentPart));
    }
    let (back, window) = device.only_back().ok_or(unsupported(API, D3d9Case::PresentChain))?;
    // 渡した窓は装置の窓に優先する。
    let window = if over == 0 { window } else { over };
    let shape = ctx.dll().image(API, back)?.shape;
    let client = super::needs::client_size(ctx, window).ok_or(unsupported(API, D3d9Case::WindowMissing))?;
    if client != (shape.width, shape.height) {
        return Err(unsupported(API, D3d9Case::PresentStretch));
    }
    let Pixels::Host(pixels) = &ctx.dll().image(API, back)?.pixels else {
        return Err(state("裏の面の画素がホストに無い"));
    };
    // ウィンドウの面は青・緑・赤・0 の並び。
    let mut shown = pixels.clone();
    for pixel in shown.as_chunks_mut::<4>().0 {
        let [blue, green, red, _] = *pixel;
        *pixel = [blue, green, red, 0];
    }
    super::needs::show_on_window(ctx, window, shown)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetRasterStatus。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: `chain` が 0 なら `out` に今の時刻の [`beam`] で D3D_OK、他は何も書かず INVALIDCALL。最後のエラーは変わらない @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_raster_status(ctx: &mut Ctx<'_, '_, D3d9>, (this, chain, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetRasterStatus";
    ctx.dll().device(API, this)?;
    if chain != 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let [_, _, rate, _] = DISPLAY_MODE;
    let (blank, line) = beam(ctx.now().nanos(), rate).ok_or(state("画面の更新の速さ"))?;
    put_words(ctx, API, out, &[u32::from(blank), line])?;
    Ok(Reply::Return(D3D_OK))
}
