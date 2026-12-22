//! IDirect3DDevice9::StretchRect。
//!
//! 実機 (guest/d3d9frame.golden・guest/d3d9view.golden): 大きさの同じ矩形は、取り方が点でも線形でも画素をそのまま写す。場面の中でも写す。
//! 同じ面、SYSTEMMEM の面から、描く先にできない面へ、面の外か空か裏返しの矩形、線形より上の取り方は D3DERR_INVALIDCALL で何も写さない。

use super::bits::lockable;
use super::device::USAGE_RENDERTARGET;
use super::image::{POOL_SYSTEMMEM, Pixels, Shape, corner_offset};
use super::{D3D_OK, D3d9, INVALIDCALL};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::geom::Rect;
use crate::win::state;

/// D3DTEXF_LINEAR。
const LINEAR: u32 = 2;

/// 番地 `rect` の矩形を、形 `shape` の面の中の矩形として読む。
///
/// # 契約
/// - 拒む: 読めない矩形なら `api` の `End`
/// - 後: NULL なら面の全体、面からはみ出すか空なら `None`、他はその矩形 @test(sake::guests d3d9frame::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, Shape) -> Result<Option<Rect<u32>>, End>)]
fn part_of(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, rect: u32, shape: Shape) -> Result<Option<Rect<u32>>, End> {
    if rect == 0 {
        return Ok(Some(shape.bounds()));
    }
    let part: Rect<i32> = abi::read_value(ctx.process(), ctx.env(), Va::new(rect)).or_unsupported(api, D3d9Case::UnreadableArgs)?;
    Ok(lockable(&part, shape.width, shape.height))
}

/// 行の幅と、矩形の左上の画素の位置 (バイト)。
#[derive(Clone, Copy, Debug)]
struct Lines {
    /// 矩形の左上の画素の位置。
    start: usize,
    /// 行の幅。
    pitch: usize,
}

impl Lines {
    /// 形 `shape` の面の矩形 `part` の行。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `End`
    /// - 後: 矩形の左上の位置と面の行の幅
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 形はどの値でも (収まらなければ拒む)
    #[flux_rs::spec(fn(Shape, Rect<u32>) -> Result<Self, End>)]
    fn of(shape: Shape, part: Rect<u32>) -> Result<Self, End> {
        let pitch = shape.pitch()?;
        let start = corner_offset(part, pitch).ok_or(state("写す矩形の位置"))?;
        Ok(Lines { start: host_len(start), pitch: host_len(pitch) })
    }
}

/// IDirect3DDevice9::StretchRect。
///
/// # 契約
/// - 拒む: 装置か面でない、読めない矩形、測っていない取り方、大きさの違う矩形か形式の違う面の組、画素がホストに無い面なら `End`
/// - 後: 冒頭の規則で拒む組なら INVALIDCALL で何も変わらず、他は写す先の矩形の画素が元の矩形の画素で D3D_OK @test(sake::guests d3d9frame::the_default_host_matches_windows) @test(sake::guests d3d9view::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 矩形を読むために `Env::mem` で書き換えられる形で借りる。面は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn stretch_rect(ctx: &mut Ctx<'_, '_, D3d9>, (this, from, source, to, place, filter): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::StretchRect";
    ctx.dll().device(API, this)?;
    let (from_shape, to_shape) = (ctx.dll().image(API, from)?.shape, ctx.dll().image(API, to)?.shape);
    if from == to || from_shape.pool == POOL_SYSTEMMEM || to_shape.usage & USAGE_RENDERTARGET == 0 || filter > LINEAR {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let (Some(source), Some(place)) = (part_of(ctx, API, source, from_shape)?, part_of(ctx, API, place, to_shape)?) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    let size = |part: Rect<u32>| (part.right.saturating_sub(part.left), part.bottom.saturating_sub(part.top));
    let (width, height) = size(source);
    if size(place) != (width, height) || from_shape.format != to_shape.format {
        return Err(unsupported(API, D3d9Case::StretchShape));
    }
    let (read, write) = (Lines::of(from_shape, source)?, Lines::of(to_shape, place)?);
    let bytes = host_len(width.checked_mul(4).ok_or(state("写す行のバイト数"))?);
    let d3d = ctx.dll_mut();
    // 元の面と写す先の面は同じ表の別のオブジェクトなので、写す先の画素を取り出しておく。
    let mut written = std::mem::take(d3d.image_mut(API, to)?.pixels.host_mut().ok_or(unsupported(API, D3d9Case::StretchShape))?);
    let hosted = if let Pixels::Host(pixels) = &d3d.image(API, from)?.pixels {
        let rows = pixels.get(read.start..).unwrap_or_default().chunks(read.pitch.max(1)).take(host_len(height));
        for (line, row) in written.get_mut(write.start..).unwrap_or_default().chunks_mut(write.pitch.max(1)).zip(rows) {
            if let (Some(line), Some(row)) = (line.get_mut(..bytes), row.get(..bytes)) {
                line.copy_from_slice(row);
            }
        }
        true
    } else {
        false
    };
    if let Some(pixels) = d3d.image_mut(API, to)?.pixels.host_mut() {
        *pixels = written;
    }
    if !hosted {
        return Err(unsupported(API, D3d9Case::StretchShape));
    }
    Ok(Reply::Return(D3D_OK))
}
