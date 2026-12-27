//! CopyRects: 面から面への写し。
//!
//! 実機 (guest/d3d8init.golden): 同じ形式の別の面の間だけ。矩形はどちらの面からも出られず、行き先の点が無ければ同じ所へ写す。

use sake::win::args::{ComObject, DataLength};
use sake_d3d9_core::d3d8::clear::Listed;
use sake_d3d9_core::d3d8::copy::{Between, Move, settle};
use super::image::{Spot, Copying, get_words, load, store};
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake_raster::geom::{Point, Rect};
use sake::win::state;

/// `count` 個の矩形 `rects` と行き先の点 `points` (0 なら同じ所) を読む。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: 写しの並び @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32, u32) -> Result<Vec<Move>, End>)]
fn read_moves(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, rects: u32, points: u32, count: u32) -> Result<Vec<Move>, End> {
    let mut moves = Vec::new();
    for index in 0..count {
        let at = |base: u32, size: u32| Listed { base, index, size }.address().ok_or(unsupported(api, D3d8Case::UnreadableArgs));
        let rect: Rect<i32> = abi::read_value(ctx.process(), ctx.env(), Va::new(at(rects, 16)?)).or_unsupported(api, D3d8Case::UnreadableArgs)?;
        let corner = if points == 0 {
            (rect.left, rect.top)
        } else {
            let [x, y] = get_words(ctx, api, at(points, 8)?)?.map(u32::cast_signed);
            (x, y)
        };
        moves.push((rect, corner));
    }
    Ok(moves)
}

/// IDirect3DDevice8::CopyRects。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 か面でない、Lock している面、深度の面、先より大きい元の全体、SYSTEMMEM のテクスチャの段への写し、読めない引数なら `End`
/// - 後: 矩形を写して D3D_OK。矩形が NULL なら元の全てを左上へ、矩形があって数が 0 なら何も写さない。同じ面、違う形式、面から出るか空の矩形は何も写さず INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで書いて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn copy_rects(ctx: &mut Ctx<'_, '_, D3d8>, (this, source, rects, count, target, points): (ComObject, ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::CopyRects";
    ctx.dll().device(API, this.0)?;
    let (from, into) = (ctx.dll().image(API, source.0)?, ctx.dll().image(API, target.0)?);
    let (whole, shapes, locked) = (from.shape.bounds(), (from.shape, into.shape), from.locked || into.locked);
    if source == target || shapes.0.format != shapes.1.format {
        return Ok(Reply::Return(INVALIDCALL));
    }
    if locked {
        return Err(unsupported(API, D3d8Case::CopyHeld));
    }
    let dirtied = ctx.dll().level(target.0).is_some() && shapes.1.pool != super::image::POOL_DEFAULT;
    if dirtied || (rects.get() == 0 && (shapes.1.width < whole.right || shapes.1.height < whole.bottom)) {
        return Err(unsupported(API, D3d8Case::CopyShape));
    }
    let moves = if rects.get() == 0 {
        let end = |side: u32| i32::try_from(side).or(Err(state("面の大きさ")));
        vec![(Rect { left: 0, top: 0, right: end(whole.right)?, bottom: end(whole.bottom)? }, (0, 0))]
    } else {
        read_moves(ctx, API, rects.get(), points.get(), count.0)?
    };
    let Some(moves) = moves.into_iter().map(|asked| settle(asked, Between { from: shapes.0, into: shapes.1 })).collect::<Option<Vec<_>>>() else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    let pixels = load(ctx, API, Spot::Object(source.0))?;
    let mut copied = load(ctx, API, Spot::Object(target.0))?;
    let pitches = (shapes.0.rows().ok_or(state("面の行の幅"))?.0, shapes.1.rows().ok_or(state("面の行の幅"))?.0);
    for (part, at) in moves {
        Copying { from: &pixels, from_pitch: pitches.0, into_pitch: pitches.1, part, at: Point { x: at.0, y: at.1 } }.onto(&mut copied).ok_or(state("写しの範囲"))?;
    }
    store(ctx, API, Spot::Object(target.0), copied)?;
    Ok(Reply::Return(D3D_OK))
}
