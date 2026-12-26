//! IDirect3DDevice9::Clear。
//!
//! 実機 (guest/d3d9init.golden、kikizake の golden/probes/d3d9clear-32): 矩形の列が無ければ視野の全て、在れば
//! それぞれの矩形と視野の重なりを塗る (数 0 と矩形の列の組は何も塗らない)。色はアルファも含めた語をそのまま書く。

use sake_d3d9_core::d3d9::sizes::Array;
use sake::guest::Va;
use sake::win::args::{Color, ComObject, DataLength, Flags, Number, SingleBits};
use sake_d3d9_core::d3d9::bits::{DepthFormat, clear_flags};
use super::image::get_words;
use sake_d3d9_core::d3d9::surface::Viewport;
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake_raster::geom::Rect;
use sake::win::state;

/// 描く先 `target` の矩形 `part` を語 `color` で塗る。
///
/// # 契約
/// - 前: `part` は面の中 @caller
/// - 拒む: 面でないか、画素がホストに無ければ `End`
/// - 後: 矩形の中の画素は `color`、外は変わらない @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: d3d
/// - 失敗: 変えうる d3d — 面を借りられずに止まる
///
/// 篩型で絞らない: 番地と色はどの値でも (引いて書くだけ)
#[flux_rs::spec(fn(&mut D3d9, &str, u32, Rect<u32>, u32) -> Result<(), End>)]
fn fill(d3d: &mut D3d9, api: &'static str, target: u32, part: Rect<u32>, color: u32) -> Result<(), End> {
    d3d.image_mut(api, target)?.pixels.host_mut().ok_or(state("描く先の画素がホストに無い"))?.fill(part, color);
    Ok(())
}

/// 符号の付いた矩形と、`within` の重なり。
///
/// # 契約
/// - 拒む: 重なりが無ければ `None`
/// - 後: 両方に入る点だけを持つ空でない矩形 @test(sake::guests d3d9init::the_default_host_matches_windows) @kani(d3d9_clear_rects)
///
/// 篩型で絞らない: 座標はどの値でも (全ての語で定まる)
pub(super) fn clipped(rect: Rect<i32>, within: Rect<u32>) -> Option<Rect<u32>> {
    let floor = |value: i32| value.max(0).cast_unsigned();
    Rect { left: floor(rect.left), top: floor(rect.top), right: floor(rect.right), bottom: floor(rect.bottom) }.overlap(within)
}

/// IDirect3DDevice9::Clear。
///
/// # 契約
/// - 拒む: 装置でないか、読めない矩形なら `End`
/// - 後: 塗れない旗なら INVALIDCALL で何も変わらず、他は描く先の求めた範囲が `color` @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 矩形を塗った後で次の矩形を読めずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, DataLength, Va, Flags, Color, SingleBits, Number)) -> Result<Reply, End>)]
pub(super) fn clear(ctx: &mut Ctx<'_, '_, D3d9>, (this, count, rects, flags, color, _depth, _stencil): (ComObject, DataLength, Va, Flags, Color, SingleBits, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::Clear";
    let device = ctx.dll().device(API, this.0)?;
    let (target, viewport, depth) = (device.target, Viewport::of(&device.state).ok_or(state("六語でない視野"))?, device.depth);
    let shape = ctx.dll().image(API, target)?.shape;
    let (format, covered) = match depth {
        Some(depth) => {
            let image = ctx.dll().image(API, depth)?;
            (Some(DepthFormat::from_word(image.shape.format).ok_or(state("深度の形式でない深度の面"))?), image.covers(shape))
        }
        None => (None, true),
    };
    let Some(read) = clear_flags(flags.0, format) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    if !read.target {
        return Ok(Reply::Return(D3D_OK));
    }
    if !covered {
        return Err(unsupported(API, D3d9Case::DepthFit));
    }
    let all = viewport.area(shape);
    if rects.get() == 0 {
        fill(ctx.dll_mut(), API, target, all, color.0)?;
        return Ok(Reply::Return(D3D_OK));
    }
    for index in 0..count.0 {
        let at = Array { base: rects.get(), stride: 16 }.at(index).ok_or(unsupported(API, D3d9Case::UnreadableArgs))?;
        let [left, top, right, bottom] = get_words::<4>(ctx, API, at)?.map(u32::cast_signed);
        if let Some(part) = clipped(Rect { left, top, right, bottom }, all) {
            fill(ctx.dll_mut(), API, target, part, color.0)?;
        }
    }
    Ok(Reply::Return(D3D_OK))
}
