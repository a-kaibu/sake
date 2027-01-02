//! IDirect3DDevice9::UpdateSurface・ColorFill・GetRenderTargetData・StretchRect。
//!
//! 実機 (guest/d3d9copy.golden): UpdateSurface は SYSTEMMEM の面から DEFAULT の面へ、形式が同じで、写す矩形も写した先の矩形も面の中に
//! 収まるときだけ写す。ColorFill は描く先にできる面と CreateOffscreenPlainSurface の DEFAULT の面だけを、視野に関わらず塗る。他の組は
//! D3DERR_INVALIDCALL で何も変えない。
//!
//! 実機 (guest/d3d9frame.golden・guest/d3d9view.golden): StretchRect は、大きさの同じ矩形は、取り方が点でも線形でも画素をそのまま写す。
//! 大きさの違う矩形は [`crate::d3d9::scale`] の規則で写す。場面の中でも写し、X8R8G8B8 と A8R8G8B8 の間は四つのバイトのまま写す
//! (guest/d3d9stretch.golden)。同じ面、SYSTEMMEM か MANAGED の面から、描く先にできない面へ、面の外か空か裏返しの矩形、線形より上の取り方は
//! D3DERR_INVALIDCALL で何も写さない。CreateOffscreenPlainSurface の DEFAULT の面へは、同じ種類の面からだけ写せる (guest/d3d9copy.golden)。

use sake_num::{Absent, OrAbsent as _, host_len};
use sake_raster::drawing::Filter;
use sake_winapi::args::{Color, ComObject, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Source, broken, copied, copy_part, part_of, paste, row_bytes, store, texels};
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d9::bits::{A8R8G8B8, X8R8G8B8};
use crate::d3d9::calling::{Calling, device, refused};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::copy::{Corner, extent, placed};
use crate::d3d9::image::{POOL_DEFAULT, POOL_SYSTEMMEM, Pixels};
use crate::d3d9::locking::spot::Spot;
use crate::d3d9::lookup::{class, image};
use crate::d3d9::object::Class;
use crate::d3d9::scale::{Axis, scaled};
use crate::d3d9::sizes::dword_bytes;
use crate::d3d9::surface::Shape;

#[cfg(test)]
mod tests;

/// D3DTEXF_POINT。
const POINT: u32 = 1;
/// D3DTEXF_LINEAR。
const LINEAR: u32 = 2;

/// IDirect3DDevice9::UpdateSurface — SYSTEMMEM の面の矩形を DEFAULT の面へ写す。
///
/// # 契約
/// - 拒む: 装置か面でない、読めない矩形か点、読めないか書けない画素なら止まる
/// - 後: 冒頭の規則に合う組なら、`point` (NULL なら左上) からの矩形の画素が元の矩形の画素で D3D_OK。他と、Lock か GetDC をしている面は INVALIDCALL で何も変わらない (guest/d3d9held.golden) @test(tests::only_system_memory_is_uploaded)
/// - 失敗: 変えうる objects — 幾つかの行を写した後で止まる
pub fn update_surface(state: Calling<'_>, (this, from, rect, to, point): (ComObject, ComObject, Va, ComObject, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let (shape, into, idle, base) = copied(objects, this.0, (from.0, to.0))?;
    if (shape.pool, into.pool) != (POOL_SYSTEMMEM, POOL_DEFAULT) || shape.format != into.format {
        return Ok(Answer::new(INVALIDCALL));
    }
    let Some(part) = part_of(&mut guest, rect, shape)? else {
        return Ok(Answer::new(INVALIDCALL));
    };
    let corner = if point.get() == 0 { [0, 0] } else { crate::d3d9::calling::read_words::<2>(&mut guest, point)?.map(u32::cast_signed) };
    let [left, top] = corner;
    let Some(placing) = placed(Corner { left, top }, part, into) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    if !shape.whole_blocks(part) || !into.whole_blocks(placing) {
        return Ok(Answer::new(INVALIDCALL));
    }
    if !idle {
        return Ok(Answer::new(INVALIDCALL));
    }
    let base = base.ok_or_else(|| broken("SYSTEMMEM の面の画素がゲストのメモリに無い"))?;
    copy_part(Calling { objects, guest }, Source { shape, base, part }, Spot::Surface(to.0), [placing.left, placing.top])?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice9::ColorFill — 面の矩形を一つの色で塗る。
///
/// # 契約
/// - 拒む: 装置か面でない、深度の面、読めない矩形、書けない画素なら止まる
/// - 後: 塗れる種類の面の、面の中の空でない矩形 (NULL なら全体) なら、その画素が `color` で D3D_OK。他は INVALIDCALL で何も変わらない @test(tests::only_targets_and_plain_surfaces_are_filled)
/// - 失敗: 変えうる objects — 幾つかの行を塗った後で止まる
pub fn color_fill(state: Calling<'_>, (this, surface, rect, color): (ComObject, ComObject, Va, Color)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    device(objects, this.0)?;
    match class(objects, surface.0)? {
        Class::Target | Class::Plain => {}
        Class::Depth => return Err(refused(D3d9Case::FillShape)),
        Class::Texture | Class::Memory => return Ok(Answer::new(INVALIDCALL)),
    }
    let filled = image(objects, surface.0)?;
    let (shape, idle) = (filled.shape, filled.idle());
    let Some(part) = part_of(&mut guest, rect, shape)? else {
        return Ok(Answer::new(INVALIDCALL));
    };
    if !idle {
        return Ok(Answer::new(INVALIDCALL));
    }
    match &mut Spot::Surface(surface.0).image_mut(objects)?.pixels {
        Pixels::Host(drawing) => {
            drawing.fill(part, color.0);
            return Ok(Answer::new(D3D_OK));
        }
        Pixels::Guest(_) => {}
        Pixels::Depth(_) => return Err(broken("塗る面が深度の面")),
    }
    let [width, height] = extent(part);
    // 16 ビットの色は、色を段ごとに丸めた画素 (使わない桁はアルファ)。
    let pixel = shape.converted().map(|format| format.cleared(color.0)).absent_with(Absent::Declined, || color.0.to_le_bytes().to_vec());
    let line = pixel.repeat(host_len(width));
    let stride = shape.line_bytes(width).ok_or_else(|| broken("面の行の幅"))?;
    paste(Calling { objects, guest }, surface.0, part, (&line.repeat(host_len(height)), stride))?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice9::GetRenderTargetData — 描く先 `target` の画素を SYSTEMMEM の面 `memory` に写す。
///
/// # 契約
/// - 拒む: 装置か面でない、形式と大きさの同じ X8R8G8B8 か A8R8G8B8 の Lock できない面から Lock していない SYSTEMMEM の面への写しでない、または書けなければ止まる
/// - 後: `target` が Lock か GetDC をしていれば INVALIDCALL で何も変わらず、他は `memory` の画素が `target` の画素で D3D_OK @test(tests::a_target_is_read_back)
/// - 失敗: 変えうる objects — 描く命令を画素にした後で書けずに止まる
pub fn get_render_target_data(state: Calling<'_>, (this, target, memory): (ComObject, ComObject, ComObject)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    device(objects, this.0)?;
    let into = image(objects, memory.0)?;
    let (shape, base, idle) = (into.shape, into.memory(), into.idle());
    let from = Spot::Surface(target.0).image_mut(objects)?;
    let alike = matches!(shape.format, X8R8G8B8 | A8R8G8B8) && from.shape == Shape { usage: from.shape.usage, pool: POOL_DEFAULT, ..shape } && shape.pool == POOL_SYSTEMMEM;
    // Lock か GetDC をしている面は読み戻せない (guest/d3d9rtlock.golden)。
    if !from.idle() {
        return Ok(Answer::new(INVALIDCALL));
    }
    let (Pixels::Host(drawing), Some(base), true, true) = (&mut from.pixels, base, alike, idle) else {
        return Err(refused(D3d9Case::CopyShape));
    };
    store(&mut guest, base.get(), &drawing.pixels())?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice9::StretchRect。
///
/// # 契約
/// - 拒む: 装置か面でない、深度の面から、読めない矩形、取り方の無い大きさの違う矩形なら止まる
/// - 後: 冒頭の規則で拒む組なら INVALIDCALL で何も変わらず、他は写す先の矩形の画素が元の矩形の画素で D3D_OK @test(tests::a_rect_is_stretched_between_targets)
/// - 失敗: 変えうる objects — 幾つかの行を写した後で止まる
pub fn stretch_rect(state: Calling<'_>, (this, from, source, to, place, filter): (ComObject, ComObject, Va, ComObject, Va, Flags)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let (from_shape, to_shape, idle, _) = copied(objects, this.0, (from.0, to.0))?;
    let allowed = match (class(objects, from.0)?, class(objects, to.0)?) {
        (Class::Target | Class::Plain | Class::Texture | Class::Depth, Class::Target) | (Class::Plain, Class::Plain) => true,
        (Class::Target | Class::Plain | Class::Texture | Class::Depth, Class::Plain | Class::Texture | Class::Depth | Class::Memory) | (Class::Memory, _) => false,
    };
    // 16 ビットの色の面は、同じ大きさの矩形を同じ形式の面へだけ写す (guest/d3d9format.golden)。
    let narrow = from_shape.converted().is_some() || to_shape.converted().is_some();
    if narrow && from_shape.format != to_shape.format {
        return Err(refused(D3d9Case::StretchShape));
    }
    if from == to || !allowed || filter.0 > LINEAR {
        return Ok(Answer::new(INVALIDCALL));
    }
    let (Some(source), Some(place)) = (part_of(&mut guest, source, from_shape)?, part_of(&mut guest, place, to_shape)?) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    if narrow && extent(place) != extent(source) {
        return Ok(Answer::new(INVALIDCALL));
    }
    let scaling = match filter.0 {
        _ if extent(place) == extent(source) => None,
        POINT => Some(Filter::Point),
        LINEAR => Some(Filter::Linear),
        _ => return Err(refused(D3d9Case::StretchShape)),
    };
    if !idle {
        return Ok(Answer::new(INVALIDCALL));
    }
    let (_, pixels) = texels(Calling { objects: &mut *objects, guest: guest.reborrow() }, Spot::Surface(from.0), D3d9Case::HeldTexels)?;
    let pitch = row_bytes(from_shape)?;
    let state = Calling { objects, guest };
    if let Some(filter) = scaling {
        let ([len, rows], [made, lines]) = (extent(source), extent(place));
        let across = Axis { start: source.left, len, made, whole: from_shape.width };
        let down = Axis { start: source.top, len: rows, made: lines, whole: from_shape.height };
        let drawn = scaled(&pixels, pitch, across, down, filter).ok_or_else(|| broken("引き伸ばす元が面の外"))?;
        paste(state, to.0, place, (&drawn, dword_bytes(made)))?;
    } else {
        let start = from_shape.offset(source, pitch).ok_or_else(|| broken("写す矩形の位置"))?;
        paste(state, to.0, place, (pixels.get(host_len(start)..).ok_or_else(|| broken("写す矩形が面の外"))?, pitch))?;
    }
    Ok(Answer::new(D3D_OK))
}
