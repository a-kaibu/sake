//! IDirect3DDevice9::Clear。
//!
//! 実機 (guest/d3d9init.golden、kikizake の golden/probes/d3d9clear-32): 矩形の列が無ければ視野の全て、在れば
//! それぞれの矩形と視野の重なりを塗る (数 0 と矩形の列の組は何も塗らない)。色はアルファも含めた語をそのまま書く。

use sake_core::end::Broken;
use sake_raster::geom::Rect;
use sake_winapi::args::{Color, ComObject, DataLength, Flags, Number, SingleBits};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::bits::{DepthFormat, clear_flags};
use super::calling::{Calling, device, read_words, refused};
use super::cases::D3d9Case;
use super::locking::spot::Spot;
use super::lookup::image;
use super::object::{Kind, Private};
use super::sizes::Array;
use super::surface::Viewport;
use crate::common::table::Table;
use crate::common::{D3D_OK, INVALIDCALL};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 描く先 `target` の矩形 `part` を語 `color` で塗る。
///
/// # 契約
/// - 前: `part` は面の中 @caller
/// - 拒む: 面でないか、画素がホストに無ければ止まる
/// - 後: 矩形の中の画素は `color`、外は変わらない @test(tests::the_target_is_painted)
fn fill(objects: &mut Table<Kind, Private>, target: u32, part: Rect<u32>, color: u32) -> Result<(), Halt> {
    Spot::Surface(target).image_mut(objects)?.pixels.host_mut().ok_or(Halt::Broken(Broken::State("描く先の画素がホストに無い")))?.fill(part, color);
    Ok(())
}

/// 符号の付いた矩形と、`within` の重なり。
///
/// # 契約
/// - 拒む: 重なりが無ければ `None`
/// - 後: 両方に入る点だけを持つ空でない矩形 @test(tests::the_target_is_painted) @kani(d3d9_clear_rects)
fn clipped(rect: Rect<i32>, within: Rect<u32>) -> Option<Rect<u32>> {
    let floor = |value: i32| value.max(0).cast_unsigned();
    Rect { left: floor(rect.left), top: floor(rect.top), right: floor(rect.right), bottom: floor(rect.bottom) }.overlap(within)
}

/// IDirect3DDevice9::Clear。
///
/// # 契約
/// - 拒む: 装置でないか、読めない矩形なら止まる
/// - 後: 塗れない旗なら INVALIDCALL で何も変わらず、他は描く先の求めた範囲が `color` @test(tests::the_target_is_painted)
/// - 失敗: 変えうる objects — 矩形を塗った後で次の矩形を読めずに止まる
pub fn clear(state: Calling<'_>, (this, count, rects, flags, color, _depth, _stencil): (ComObject, DataLength, Va, Flags, Color, SingleBits, Number)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let bound = device(objects, this.0)?;
    let viewport = Viewport::of(&bound.state).ok_or(Halt::Broken(Broken::State("六語でない視野")))?;
    let (target, depth) = (bound.target, bound.depth);
    let shape = image(objects, target)?.shape;
    let (format, covered) = match depth {
        Some(depth) => {
            let depth = image(objects, depth)?;
            (Some(DepthFormat::from_word(depth.shape.format).ok_or(Halt::Broken(Broken::State("深度の形式でない深度の面")))?), depth.covers(shape))
        }
        None => (None, true),
    };
    let Some(read) = clear_flags(flags.0, format) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    if !read.target {
        return Ok(Answer::new(D3D_OK));
    }
    if !covered {
        return Err(refused(D3d9Case::DepthFit));
    }
    let all = viewport.area(shape);
    if rects.get() == 0 {
        fill(objects, target, all, color.0)?;
        return Ok(Answer::new(D3D_OK));
    }
    for index in 0..count.0 {
        let at = Array { base: rects.get(), stride: 16 }.at(index).ok_or_else(|| refused(D3d9Case::UnreadableArgs))?;
        let [left, top, right, bottom] = read_words(&mut guest, Va::new(at))?.map(u32::cast_signed);
        if let Some(part) = clipped(Rect { left, top, right, bottom }, all) {
            fill(objects, target, part, color.0)?;
        }
    }
    Ok(Answer::new(D3D_OK))
}
