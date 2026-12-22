//! 装置の、描く状態に関わらない方法: マウスの印、ガンマの表、GetInfo、ValidateDevice、残りの資源。

use super::adapter::DISPLAY_MODE;
use super::image::put_words;
use super::{D3D_OK, D3d8, INVALIDCALL};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::D3d8Case;
use crate::win::ctx::Ctx;
use crate::win::d3d::beam::beam;
use crate::win::state;

/// E_FAIL。
const FAIL: u32 = 0x8000_4005;
/// S_FALSE。
const FALSE: u32 = 1;
/// GetAvailableTextureMem の答え。実機の値は残りのメモリで変わる。DirectX の時代のソフトが大きすぎる数で桁あふれしない 512 MB。
const TEXTURE_MEMORY: u32 = 0x2000_0000;
/// D3DGAMMARAMP のバイト数 (赤・緑・青の 256 語ずつ)。
const GAMMA: usize = 1536;
/// GetInfo の構造体のバイト数の限り。
const INFO_LIMIT: u32 = 0x1000;

/// IDirect3DDevice8::GetAvailableTextureMem。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `End`
/// - 後: 0 でない決まったバイト数 @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_available_texture_mem(ctx: &mut Ctx<'_, '_, D3d8>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetAvailableTextureMem";
    ctx.dll().device(API, this)?;
    Ok(Reply::Return(TEXTURE_MEMORY))
}

/// IDirect3DDevice8::ResourceManagerDiscardBytes — 中身はいつもゲストかホストのメモリにあり、捨てる写しは無い。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `End`
/// - 後: D3D_OK @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn resource_manager_discard_bytes(ctx: &mut Ctx<'_, '_, D3d8>, (this, _bytes): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::ResourceManagerDiscardBytes";
    ctx.dll().device(API, this)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::SetCursorProperties。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、絵を渡せば `End`
/// - 後: 絵が NULL なら INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_cursor_properties(ctx: &mut Ctx<'_, '_, D3d8>, (this, _x, _y, image): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetCursorProperties";
    ctx.dll().device(API, this)?;
    if image == 0 { Ok(Reply::Return(INVALIDCALL)) } else { Err(unsupported(API, D3d8Case::CursorImage)) }
}

/// IDirect3DDevice8::ShowCursor — 絵を据えた印は無い。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `End`
/// - 後: 前に見えていたか (いつも 0) @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn show_cursor(ctx: &mut Ctx<'_, '_, D3d8>, (this, _show): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::ShowCursor";
    ctx.dll().device(API, this)?;
    Ok(Reply::Return(0))
}

/// 据えていない D3DGAMMARAMP。
///
/// # 契約
/// - 後: 色ごとに、0 から 255 の番号そのもの @test(sake::guests d3d8state::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない (番号を並べるだけ)
#[flux_rs::spec(fn() -> Vec<u8>)]
fn plain_ramp() -> Vec<u8> {
    let mut bytes = Vec::with_capacity(GAMMA);
    for _ in 0..3 {
        for value in 0..256u16 {
            bytes.extend(value.to_le_bytes());
        }
    }
    bytes
}

/// IDirect3DDevice8::SetGammaRamp — 窓の装置のガンマは画面に効かない。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、読めない引数なら `End`
/// - 後: 表を覚えて 0 @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_gamma_ramp(ctx: &mut Ctx<'_, '_, D3d8>, (this, _flags, ramp): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetGammaRamp";
    ctx.dll().device(API, this)?;
    let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(ramp), GAMMA).or_unsupported(API, D3d8Case::UnreadableArgs)?;
    ctx.dll_mut().device_mut(API, this)?.gamma = Some(bytes);
    Ok(Reply::Return(0))
}

/// IDirect3DDevice8::GetGammaRamp。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 覚えた表か、番号そのものの表を書いて 0 @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_gamma_ramp(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetGammaRamp";
    let bytes = ctx.dll().device(API, this)?.gamma.clone().unwrap_or_else(plain_ramp);
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &bytes).or_unsupported(API, D3d8Case::UnwritableOut)?;
    Ok(Reply::Return(0))
}

/// IDirect3DDevice8::GetInfo。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、8 からの番号、書けない出力先なら `End`
/// - 後: 構造体に 0 を書いて、0 から 3 は E_FAIL、4 から 7 は S_FALSE @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_info(ctx: &mut Ctx<'_, '_, D3d8>, (this, kind, out, size): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetInfo";
    ctx.dll().device(API, this)?;
    let answer = match kind {
        0..=3 => FAIL,
        4..=7 => FALSE,
        _ => return Err(unsupported(API, D3d8Case::InfoKind)),
    };
    if size > INFO_LIMIT {
        return Err(unsupported(API, D3d8Case::InfoKind));
    }
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &vec![0; host_len(size)]).or_unsupported(API, D3d8Case::UnwritableOut)?;
    Ok(Reply::Return(answer))
}

/// IDirect3DDevice8::ValidateDevice。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 描く回数 1 を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn validate_device(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::ValidateDevice";
    ctx.dll().device(API, this)?;
    put_words(ctx, API, out, &[1])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::DeletePatch — 描いた曲面は無い。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `End`
/// - 後: INVALIDCALL @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn delete_patch(ctx: &mut Ctx<'_, '_, D3d8>, (this, _handle): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::DeletePatch";
    ctx.dll().device(API, this)?;
    Ok(Reply::Return(INVALIDCALL))
}

/// IDirect3DDevice8::DrawRectPatch — 描画装置は曲面を描けない (D3DCAPS8 の DevCaps に曲面の旗が無い)。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `End`
/// - 後: E_FAIL @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn draw_rect_patch(ctx: &mut Ctx<'_, '_, D3d8>, (this, _handle, _segments, _info): (u32, u32, u32, u32)) -> Result<Reply, End> {
    ctx.dll().device("IDirect3DDevice8::DrawRectPatch", this)?;
    Ok(Reply::Return(FAIL))
}

/// IDirect3DDevice8::DrawTriPatch — [`draw_rect_patch`] と同じく描けない。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ `End`
/// - 後: E_FAIL @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn draw_tri_patch(ctx: &mut Ctx<'_, '_, D3d8>, (this, _handle, _segments, _info): (u32, u32, u32, u32)) -> Result<Reply, End> {
    ctx.dll().device("IDirect3DDevice8::DrawTriPatch", this)?;
    Ok(Reply::Return(FAIL))
}

/// IDirect3DDevice8::GetRasterStatus。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: `out` に今の時刻の [`beam`] を書いて D3D_OK @test(sake::guests d3d8draw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_raster_status(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetRasterStatus";
    ctx.dll().device(API, this)?;
    let [_, _, rate, _] = DISPLAY_MODE;
    let (blank, line) = beam(ctx.now().nanos(), rate).ok_or(state("画面の更新の速さ"))?;
    put_words(ctx, API, out, &[u32::from(blank), line])?;
    Ok(Reply::Return(D3D_OK))
}
