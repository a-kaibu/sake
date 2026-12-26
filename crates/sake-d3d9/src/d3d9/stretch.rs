//! IDirect3DDevice9::StretchRect。
//!
//! 実機 (guest/d3d9frame.golden・guest/d3d9view.golden): 大きさの同じ矩形は、取り方が点でも線形でも画素をそのまま写す。大きさの違う矩形は
//! [`super::scale`] の規則で写す。場面の中でも写し、X8R8G8B8 と A8R8G8B8 の間は四つのバイトのまま写す (guest/d3d9stretch.golden)。
//! 同じ面、SYSTEMMEM か MANAGED の面から、描く先にできない面へ、面の外か空か裏返しの矩形、線形より上の取り方は D3DERR_INVALIDCALL で何も
//! 写さない。CreateOffscreenPlainSurface の DEFAULT の面へは、同じ種類の面からだけ写せる (guest/d3d9copy.golden)。

use sake_d3d9_core::d3d9::sizes::dword_bytes;
use sake::win::args::{ComObject, Flags};
use sake_d3d9_core::d3d9::bits::lockable;
use sake_d3d9_core::d3d9::copy::extent;
use super::copy::{paste, texels};
use super::image::{Extent, Shape, Spot};
use super::object::Class;
use sake_d3d9_core::d3d9::scale::{Axis, scaled};
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake_raster::drawing::Filter;
use sake_raster::geom::Rect;
use sake::win::state;

/// D3DTEXF_POINT。
const POINT: u32 = 1;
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
pub(super) fn part_of(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, rect: u32, shape: Shape) -> Result<Option<Rect<u32>>, End> {
    if rect == 0 {
        return Ok(Some(shape.bounds()));
    }
    let part: Rect<i32> = abi::read_value(ctx.process(), ctx.env(), Va::new(rect)).or_unsupported(api, D3d9Case::UnreadableArgs)?;
    Ok(lockable(&part, shape.width, shape.height))
}

/// IDirect3DDevice9::StretchRect。
///
/// # 契約
/// - 拒む: 装置か面でない、深度の面から、読めない矩形、取り方の無い大きさの違う矩形、Lock か GetDC をしている面なら `End`
/// - 後: 冒頭の規則で拒む組なら INVALIDCALL で何も変わらず、他は写す先の矩形の画素が元の矩形の画素で D3D_OK @test(sake::guests d3d9stretch::the_default_host_matches_windows) @test(sake::guests d3d9frame::the_default_host_matches_windows) @test(sake::guests d3d9view::the_default_host_matches_windows) @test(sake::guests d3d9copy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ComObject, Va, ComObject, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn stretch_rect(ctx: &mut Ctx<'_, '_, D3d9>, (this, from, source, to, place, filter): (ComObject, ComObject, Va, ComObject, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::StretchRect";
    let (from_image, to_image) = ctx.dll().copied_images(API, this.0, (from, to))?;
    let (from_shape, to_shape) = (from_image.shape, to_image.shape);
    let allowed = match (ctx.dll().class(API, from.0)?, ctx.dll().class(API, to.0)?) {
        (Class::Target | Class::Plain | Class::Texture | Class::Depth, Class::Target) | (Class::Plain, Class::Plain) => true,
        (Class::Target | Class::Plain | Class::Texture | Class::Depth, Class::Plain | Class::Texture | Class::Depth | Class::Memory) | (Class::Memory, _) => false,
    };
    // 16 ビットの色の面は、同じ大きさの矩形を同じ形式の面へだけ写す (guest/d3d9format.golden)。
    let narrow = from_shape.converted().is_some() || to_shape.converted().is_some();
    if narrow && from_shape.format != to_shape.format {
        return Err(unsupported(API, D3d9Case::StretchShape));
    }
    if from == to || !allowed || filter.0 > LINEAR {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let (Some(source), Some(place)) = (part_of(ctx, API, source.get(), from_shape)?, part_of(ctx, API, place.get(), to_shape)?) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    if narrow && extent(place) != extent(source) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let scaling = match filter.0 {
        _ if extent(place) == extent(source) => None,
        POINT => Some(Filter::Point),
        LINEAR => Some(Filter::Linear),
        _ => return Err(unsupported(API, D3d9Case::StretchShape)),
    };
    if !ctx.dll().image(API, to.0)?.idle() {
        return Err(unsupported(API, D3d9Case::CopyHeld));
    }
    let (_, pixels) = texels(ctx, API, Spot::Surface(from.0), D3d9Case::CopyHeld)?;
    let pitch = from_shape.pitch()?;
    if let Some(filter) = scaling {
        let ([len, rows], [made, lines]) = (extent(source), extent(place));
        let across = Axis { start: source.left, len, made, whole: from_shape.width };
        let down = Axis { start: source.top, len: rows, made: lines, whole: from_shape.height };
        let drawn = scaled(&pixels, pitch, across, down, filter).ok_or(state("引き伸ばす元が面の外"))?;
        paste(ctx, API, to.0, place, &drawn, dword_bytes(made))?;
    } else {
        let start = from_shape.offset(source, pitch).ok_or(state("写す矩形の位置"))?;
        paste(ctx, API, to.0, place, pixels.get(host_len(start)..).ok_or(state("写す矩形が面の外"))?, pitch)?;
    }
    Ok(Reply::Return(D3D_OK))
}
