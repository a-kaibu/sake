//! IDirect3DDevice9::Clear。
//!
//! 実機 (guest/d3d9init.golden、kikizake の golden/probes/d3d9clear-32): 矩形の列が無ければ描く先の全て、在れば
//! それぞれの矩形と描く先の重なりを塗る (数 0 と矩形の列の組は何も塗らない)。色はアルファも含めた語をそのまま書く。

use super::bits::{DepthFormat, clear_flags};
use super::image::{Image, Pixels, get_words};
use super::{D3D_OK, D3d9, INVALIDCALL};
use crate::end::End;
use crate::guest::host_len;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::geom::Rect;
use crate::win::state;

/// 面の矩形 `part` を語 `color` で塗る。
///
/// # 契約
/// - 前: `part` は面の中 @caller
/// - 拒む: 面の行の幅が表せなければ `End`
/// - 後: 矩形の中の画素は `color`、外は変わらない @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: image
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 色はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Image, Rect<u32>, u32) -> Result<(), End>)]
fn paint(image: &mut Image, part: Rect<u32>, color: u32) -> Result<(), End> {
    let pitch = host_len(image.shape.pitch()?);
    let Pixels::Host(pixels) = &mut image.pixels else {
        return Err(state("描く先の画素がホストに無い"));
    };
    let (left, width) = (host_len(part.left), host_len(part.right.saturating_sub(part.left)));
    let (top, height) = (host_len(part.top), host_len(part.bottom.saturating_sub(part.top)));
    let word = color.to_le_bytes();
    for row in pixels.chunks_exact_mut(pitch).skip(top).take(height) {
        for pixel in row.as_chunks_mut::<4>().0.iter_mut().skip(left).take(width) {
            *pixel = word;
        }
    }
    Ok(())
}

/// 符号の付いた矩形と、`within` の重なり。
///
/// # 契約
/// - 拒む: 重なりが無ければ `None`
/// - 後: 両方に入る点だけを持つ空でない矩形 @test(sake::guests d3d9init::the_default_host_matches_windows) @kani(d3d9_clear_rects)
///
/// 篩型で絞らない: 座標はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(Rect<i32>, Rect<u32>) -> Option<Rect<u32>>)]
pub(super) fn clipped(rect: Rect<i32>, within: Rect<u32>) -> Option<Rect<u32>> {
    let floor = |value: i32| u32::try_from(value).unwrap_or(0);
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn clear(ctx: &mut Ctx<'_, '_, D3d9>, (this, count, rects, flags, color, _depth, _stencil): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::Clear";
    let device = ctx.dll().device(API, this)?;
    let (target, depth) = (device.target, device.depth);
    let depth = match depth {
        Some(depth) => Some(DepthFormat::from_word(ctx.dll().image(API, depth)?.shape.format).ok_or(state("自動の深度の面の形式でない深度の面"))?),
        None => None,
    };
    let Some(read) = clear_flags(flags, depth) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    if !read.target {
        return Ok(Reply::Return(D3D_OK));
    }
    let shape = ctx.dll().image(API, target)?.shape;
    let all = Rect { left: 0, top: 0, right: shape.width, bottom: shape.height };
    if rects == 0 {
        paint(ctx.dll_mut().image_mut(API, target)?, all, color)?;
        return Ok(Reply::Return(D3D_OK));
    }
    for index in 0..count {
        let at = index.checked_mul(16).and_then(|skip| rects.checked_add(skip)).ok_or(unsupported(API, D3d9Case::UnreadableArgs))?;
        let [left, top, right, bottom] = get_words::<4>(ctx, API, at)?.map(u32::cast_signed);
        if let Some(part) = clipped(Rect { left, top, right, bottom }, all) {
            paint(ctx.dll_mut().image_mut(API, target)?, part, color)?;
        }
    }
    Ok(Reply::Return(D3D_OK))
}
