//! IDirect3DDevice9::Present と GetRasterStatus。

use super::adapter::DISPLAY_MODE;
use super::image::{Pixels, put_words};
use super::{D3D_OK, D3d9, INVALIDCALL};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::state;

/// IDirect3DDevice9::Present — 裏の面を装置の窓のクライアント領域へ写す。
///
/// 実機 (guest/d3d9state.golden): 場面の中では D3DERR_INVALIDCALL。COPY の装置の裏の面は写した後も変わらない。
/// 裏の面が二つ以上の装置 (guest/d3d9flip.golden) は [`rotate`] で画素を回す。
///
/// # 契約
/// - 拒む: 装置でない、NULL でない矩形・領域、無い窓、裏の面と大きさの違うクライアント領域なら `End`
/// - 後: 場面の中なら INVALIDCALL。他は D3D_OK で最後のエラーは 0、見えている窓 (`over` が NULL でなければその窓) のクライアント領域は 0 番の裏の面の色。裏の面が二つ以上なら画素を回す @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d9flip::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 窓へ写す途中か、写した後で止まる
/// - 順序: 窓へ写してから画素を回し、最後のエラーを 0 にする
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
    let back = device.backs.first;
    // 渡した窓は装置の窓に優先する。
    let window = if over == 0 { device.window } else { over };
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
    rotate(ctx.dll_mut(), API, this)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(D3D_OK))
}

/// 装置 `this` の裏の面の画素を、表の面と共に一つ回す。
///
/// 実機 (guest/d3d9flip.golden): 裏の面が二つ以上の DISCARD の装置は、Present の後、どの裏の面も一つ後の裏の面の画素を持ち、最後の
/// 裏の面は、今まで表に出ていた面の画素を持つ (初めの表の面は 0)。面のオブジェクトは変わらない。
///
/// # 契約
/// - 拒む: 装置でないか、装置の裏の面が無ければ `End`
/// - 後: 裏の面が一つなら何も変えず、他は画素が一つずつ前へ回る @test(sake::guests d3d9flip::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 変えうる d3d — 途中まで回して止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, u32) -> Result<(), End>)]
fn rotate(d3d: &mut D3d9, api: &'static str, this: u32) -> Result<(), End> {
    let backs = &mut d3d.device_mut(api, this)?.backs;
    let first = backs.first;
    let Some(flip) = &mut backs.flip else { return Ok(()) };
    let chain: Vec<u32> = std::iter::once(first).chain(flip.later.iter().copied()).collect();
    // 後ろから、一つ後の面の画素を受け取って自分の画素を前へ渡す。
    let mut carried = std::mem::replace(&mut flip.front, Pixels::Host(Vec::new()));
    for back in chain.into_iter().rev() {
        std::mem::swap(&mut d3d.image_mut(api, back)?.pixels, &mut carried);
    }
    if let Some(flip) = &mut d3d.device_mut(api, this)?.backs.flip {
        flip.front = carried;
    }
    Ok(())
}

/// 一枚の表示の走査線の数。実機で一枚のうち見えない間の割合と、見える間の最後の走査線から。
const LINES: u64 = 834;
/// 走査線の番号の見える数。表示の高さ 768 より多い (実機は 798 番まで答えた)。
const SHOWN: u64 = 799;

/// 時刻 `nanos` の、毎秒 `rate` 枚の表示の (垂直の帰線の間か, 走査線)。
///
/// # 契約
/// - 拒む: 更新の速さが 0 なら `None`
/// - 後: 一枚の初めの [`SHOWN`] / [`LINES`] は偽と 0 から増える走査線、残りは真と 0 @test(sake::guests d3d9state::the_default_host_matches_windows) @kani(d3d9_raster_wraps)
///
/// 篩型で絞らない: 時刻はどの値でも (一枚の長さで割った余りを見る)
#[flux_rs::spec(fn(u64, u32) -> Option<(bool, u32)>)]
pub(super) fn beam(nanos: u64, rate: u32) -> Option<(bool, u32)> {
    // 一枚の長さ (ナノ秒) と、その中の位置。
    let frame = 1_000_000_000u64.checked_div(u64::from(rate))?;
    let at = nanos.checked_rem(frame)?;
    let line = at.checked_mul(LINES)?.checked_div(frame)?;
    if line < SHOWN { Some((false, u32::try_from(line).ok()?)) } else { Some((true, 0)) }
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

#[cfg(kani)]
mod proofs;
