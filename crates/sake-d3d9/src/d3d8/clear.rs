//! Clear: 描く先を一つの色で塗る。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden): 矩形はビューポートと描く先の中だけを塗る。数が 0 で矩形があれば何も塗らず、数があって矩形が
//! NULL なら全てを塗る。16 ビットの色は 8 ビットの段を近い方へ丸める。

use sake::win::args::{Color, ComObject, DataLength, Flags, Number, SingleBits};
use super::draw::{grain, put_depths, take_depths};
use super::image::{Spot, load, store};
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake_raster::fixed3d::Format;
use sake_raster::geom::Rect;
use sake::win::state;
use sake_d3d9_core::d3d8::clear::{Asked, DepthClear, Depths, Listed, STENCIL, TARGET, ZBUFFER, bury, clipped, paint, window};
use sake_d3d9_core::d3d8::update::Written;

/// `count` 個の矩形 `rects` の、`window` の中の部分。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: 矩形ごとの重なり。`rects` が 0 なら `window` @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32, Rect<u32>) -> Result<Vec<Rect<u32>>, End>)]
fn read_parts(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, rects: u32, count: u32, window: Rect<u32>) -> Result<Vec<Rect<u32>>, End> {
    if rects == 0 {
        return Ok(vec![window]);
    }
    let mut parts = Vec::new();
    for index in 0..count {
        let at = Listed { base: rects, index, size: 16 }.address().ok_or(unsupported(api, D3d8Case::UnreadableArgs))?;
        let rect: Rect<i32> = abi::read_value(ctx.process(), ctx.env(), Va::new(at)).or_unsupported(api, D3d8Case::UnreadableArgs)?;
        parts.push(clipped(rect, window));
    }
    Ok(parts)
}

/// IDirect3DDevice8::Clear。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない形式の色、Lock できる深度の面の深度、読めない矩形なら `End`
/// - 後: 描く先の矩形を色で、深度の面の矩形を深度とステンシルの値で塗って D3D_OK。受けない旗は何も塗らず INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塗った画素を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, DataLength, Va, Flags, Color, SingleBits, Number)) -> Result<Reply, End>)]
pub(super) fn clear(ctx: &mut Ctx<'_, '_, D3d8>, (this, count, rects, flags, color, z, stencil): (ComObject, DataLength, Va, Flags, Color, SingleBits, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::Clear";
    let device = ctx.dll().device(API, this.0)?;
    let (target, under) = (device.target, device.depth);
    let shape = ctx.dll().image(API, target)?.shape;
    let area = window(&ctx.dll().device(API, this.0)?.state, shape.bounds());
    let form = under.map(|depth| ctx.dll().image(API, depth)).transpose()?.map(|depth| depth.shape.format);
    if !(Asked { flags: flags.0, depth: form }).takes() {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let parts = read_parts(ctx, API, rects.get(), count.0, area)?;
    if flags.0 & TARGET != 0 {
        let pixel = Format::of(shape.format).ok_or(unsupported(API, D3d8Case::ClearFormat))?.cleared(color.0);
        let mut pixels = load(ctx, API, Spot::Object(target))?;
        for part in &parts {
            paint(Written { pixels: &mut pixels, shape }, *part, &pixel).ok_or(state("塗る矩形"))?;
        }
        store(ctx, API, Spot::Object(target), pixels)?;
    }
    if let (Some(depth), Some(form), true) = (under, form, flags.0 & (ZBUFFER | STENCIL) != 0) {
        let deep = grain(form).ok_or(unsupported(API, D3d8Case::ClearFormat))?.depth(f32::from_bits(z.0));
        let buried = DepthClear { flags: flags.0, deep, stencil: stencil.0 }.buried();
        let width = ctx.dll().image(API, depth)?.shape.width;
        let mut depths = take_depths(ctx, API, depth)?;
        bury(Depths { pixels: &mut depths, width }, &parts, buried);
        put_depths(ctx, API, depth, depths)?;
    }
    Ok(Reply::Return(D3D_OK))
}
