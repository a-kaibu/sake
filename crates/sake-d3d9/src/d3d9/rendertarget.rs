//! 描く先: CreateRenderTarget・SetRenderTarget と、視野の計算と、使えるテクスチャのメモリの量。
//!
//! 実機 (guest/d3d9frame.golden・guest/d3d9view.golden): 描く先を据えると、同じ面でも視野と切り取りの矩形はその面の全体になる。据えた面の見せる参照は
//! 増えず、参照が 0 になっても外すまで残る ([`super::object`])。描く先にできない面と NULL は D3DERR_INVALIDCALL で何も変えない。

use sake::guest::Va;
use sake::win::args::{Bool32, ComObject, D3dFormat, Index, Number, ValueType};
use sake_d3d9_core::d3d9::bits::{A8R8G8B8, X8R8G8B8};
use super::object::counts::{pin, unpin};
use super::device::{TARGETS, USAGE_RENDERTARGET};
use super::image::{Image, POOL_DEFAULT, Shape, put_words};
use super::object::{Kind, Surface, give_child};
use super::texture::LARGEST;
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;

/// IDirect3DDevice9::SetRenderTarget。
///
/// # 契約
/// - 拒む: 装置でない、1 番から 4 番、NULL でも面でもないものなら `End`
/// - 後: 描く先にできる面なら 0 番の描く先はその面、視野と切り取りの矩形はその全体で D3D_OK。前の描く先は、参照が無ければ消える。4 番を超える番号・NULL・描く先にできない面なら INVALIDCALL で何も変わらない @test(sake::guests d3d9frame::the_default_host_matches_windows) @test(sake::guests d3d9view::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 据え替えた後で前の描く先を消す途中で止まる
/// - 順序: 据え替えてから前の描く先を消す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_render_target(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, surface): (ComObject, Index, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetRenderTarget";
    ctx.dll().device(API, this.0)?;
    match index.0 {
        0 => {}
        1..=TARGETS => return Err(unsupported(API, D3d9Case::TargetIndex)),
        _ => return Ok(Reply::Return(INVALIDCALL)),
    }
    if surface.0 == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let shape = ctx.dll().image(API, surface.0)?.shape;
    if shape.usage & USAGE_RENDERTARGET == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    pin(ctx.dll_mut(), API, surface.0)?;
    let device = ctx.dll_mut().device_mut(API, this.0)?;
    let before = std::mem::replace(&mut device.target, surface.0);
    device.state.fit(shape.width, shape.height);
    unpin(ctx, API, before)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::CreateRenderTarget。
///
/// # 契約
/// - 拒む: 装置でない、共有のハンドル、標本を重ねる面、X8R8G8B8 でも A8R8G8B8 でもない形式、16384 より大きい一辺、書けない出力先、尽きた資源なら `End`
/// - 後: 一辺が 0 なら INVALIDCALL と NULL、他は参照 1 の、画素の全て 0 の新しい描く先の面 @test(sake::guests d3d9frame::the_default_host_matches_windows) @test(sake::guests d3d9stretch::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Number, Number, D3dFormat, ValueType, Number, Bool32, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_render_target(ctx: &mut Ctx<'_, '_, D3d9>, (this, width, height, format, samples, quality, lockable, out, shared): (ComObject, Number, Number, D3dFormat, ValueType, Number, Bool32, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreateRenderTarget";
    ctx.dll().device(API, this.0)?;
    if shared.get() != 0 {
        return Err(unsupported(API, D3d9Case::SharedHandle));
    }
    if !matches!((format.0, samples.0, quality.0), (X8R8G8B8 | A8R8G8B8, 0, 0)) || width.0 > LARGEST || height.0 > LARGEST {
        return Err(unsupported(API, D3d9Case::TargetShape));
    }
    if width.0 == 0 || height.0 == 0 {
        put_words(ctx, API, out.get(), &[0])?;
        return Ok(Reply::Return(INVALIDCALL));
    }
    let mut image = Image::hosted(Shape { format: format.0, usage: USAGE_RENDERTARGET, pool: POOL_DEFAULT, width: width.0, height: height.0, depth: 1 })?;
    image.lockable = lockable.0 != 0;
    give_child(ctx, API, this.0, Kind::Surface(Surface::Own { device: this.0, image }), out.get())
}

/// 装置の持つテクスチャのメモリの量 (バイト)。実機の答えは装置ごとに違い、CI の Windows の値。
const TEXTURE_MEMORY: u64 = 1 << 32;
/// 答えの刻み (バイト)。
const MEMORY_STEP: u64 = 1 << 20;
/// 答えの最大: 32 ビットに収まる最大の [`MEMORY_STEP`] の倍数。
const MOST_MEMORY: u64 = 0xFFF0_0000;

/// DEFAULT の資源が `used` バイトのときの、使えるテクスチャのメモリの答え。
///
/// # 契約
/// - 後: 装置のメモリから `used` を引いた量に最も近い 1 MiB の倍数。32 ビットに収まらなければ収まる最大の倍数 @test(sake::guests d3d9view::the_default_host_matches_windows) @kani(d3d9_texture_memory)
///
/// 篩型で絞らない: 量はどの値でも (装置のメモリより多ければ 0)
fn texture_memory_left(used: u64) -> u32 {
    let left = TEXTURE_MEMORY.saturating_sub(used).saturating_add(MEMORY_STEP / 2);
    let steps = left.checked_div(MEMORY_STEP).unwrap_or(0).saturating_mul(MEMORY_STEP);
    let [first, second, third, fourth, ..] = steps.min(MOST_MEMORY).to_le_bytes();
    u32::from_le_bytes([first, second, third, fourth])
}

/// IDirect3DDevice9::GetAvailableTextureMem。
///
/// # 契約
/// - 拒む: 装置でないか、資源のバイト数が 32 ビットに収まらなければ `End`
/// - 後: 装置の DEFAULT の資源のバイト数の [`texture_memory_left`] @test(sake::guests d3d9frame::the_default_host_matches_windows) @test(sake::guests d3d9view::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_available_texture_mem(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().device("IDirect3DDevice9::GetAvailableTextureMem", this.0)?;
    Ok(Reply::Return(texture_memory_left(ctx.dll().video_bytes(this.0)?)))
}

#[cfg(kani)]
mod proofs;
