//! 画像の画素をロックした面に書く。

use sake_geom::Size;
use sake_num::host_len;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::begin::picture;
use super::faces::{filter_of, format_of};
use super::types::{Job, Surface};
use super::{A8P8, BOX, DEFAULT, P8};
use crate::address::{Rows, Slices, Stride};
use crate::bitmap::{Bitmap, MipFilter, Place};
use crate::calls::outside::INVALIDCALL;
use crate::calls::texture::Shape;
use crate::calls::{Locked, Math, blocks_made, broken, refused, write_rows};
use crate::cases::D3dx9Case;
use crate::dxt::{self, Codec};
use crate::image::Info;
use crate::load::{self as rules, Cells, Colors, Filter, Image, Solid};

/// `image` を `surface` のロックした所に直して書く。
pub(super) fn paint(state: &mut Math<'_>, surface: Surface, image: Image<'_>, filter: Filter, key: u32) -> Result<(), Halt> {
    let format = format_of(surface.format)?;
    let size = Size { width: surface.width, height: surface.height };
    let made = rules::load(image, format, size, filter, key).ok_or(broken("読む画素が足りない"))?;
    let line = host_len(format.row_bytes(surface.width));
    write_rows(&mut state.guest, &made, line, Locked { pitch: surface.pitch, bits: surface.bits })
}

/// 面の間を詰めた `made` を、ロックした立体に書く。
pub(super) fn paint_solid(state: &mut Math<'_>, surface: Surface, made: &[u8], line: u32) -> Result<(), Halt> {
    let length = Rows { pitch: line, line, height: surface.height }.length().ok_or(refused(D3dx9Case::UnmeasuredRect))?;
    for (z, slice) in (0u32..).zip(made.chunks_exact(host_len(length))) {
        let at = Stride { base: surface.bits, step: surface.slice }.at(z);
        write_rows(&mut state.guest, slice, host_len(line), Locked { pitch: surface.pitch, bits: at })?;
    }
    Ok(())
}

/// 画像を `filter` で段に書く。
pub(super) fn paint_picture(state: &mut Math<'_>, job: &Job) -> Result<u32, Halt> {
    let Some(asked) = filter_of(job.ask.filter)? else { return Ok(INVALIDCALL) };
    let filter = if job.ask.shape == Shape::Cube { asked.on_cube_face() } else { asked };
    let Ok((found, picture)) = picture(state, &job.ask, Place { face: job.face, level: job.level })? else { return Err(refused(D3dx9Case::UnreadableImage)) };
    let solid = job.surface.depth > 1 || found.depth > 1 && job.ask.shape == Shape::Volume;
    if solid && (matches!(job.surface.format, P8 | A8P8) || Codec::from_code(job.surface.format).is_some() || picture.blocks.is_some()) {
        return Err(refused(D3dx9Case::UnmeasuredBlockLoad));
    }
    if solid {
        let format = format_of(job.surface.format)?;
        let pitch = picture.format.row_bytes(found.width);
        let slice_pitch = Rows { pitch, line: pitch, height: found.height }.length().ok_or(refused(D3dx9Case::UnmeasuredRect))?;
        let slice = Image { format: picture.format, width: found.width, height: found.height, pitch, bytes: &picture.bytes };
        let source = Solid { slice, depth: found.depth, slice_pitch };
        let cells = Cells { size: Size { width: job.surface.width, height: job.surface.height }, depth: job.surface.depth };
        if filter.unpinned(Cells { size: Size { width: found.width, height: found.height }, depth: found.depth }, cells) {
            return Err(refused(D3dx9Case::UnmeasuredFilter));
        }
        let made = rules::load_solid(source, format, cells, filter, job.ask.key).ok_or(broken("読む画素が足りない"))?;
        paint_solid(state, job.surface, &made, format.row_bytes(job.surface.width))?;
        return Ok(0);
    }
    if matches!(job.surface.format, P8 | A8P8) {
        paint_indices(state, job, &found, &picture)?;
        return Ok(0);
    }
    let size = Size { width: found.width, height: found.height };
    if job.ask.shape == Shape::Cube && filter.unpinned_on_face(size, Size { width: job.surface.width, height: job.surface.height }) {
        return Err(refused(D3dx9Case::UnmeasuredFilter));
    }
    if let Some(codec) = Codec::from_code(job.surface.format) {
        paint_blocks(state, job, (codec, filter), (size, &picture))?;
        return Ok(0);
    }
    if let Some(codec) = picture.blocks {
        let colors = dxt::decode(codec, &picture.bytes, size, control(state)?).ok_or(broken("読む画素が足りない"))?;
        let format = format_of(job.surface.format)?;
        let surface = Size { width: job.surface.width, height: job.surface.height };
        let made = rules::load_colors(Colors { size, colors: &colors }, format, surface, filter, job.ask.key).ok_or(broken("読む画素が足りない"))?;
        let line = host_len(format.row_bytes(job.surface.width));
        write_rows(&mut state.guest, &made, line, Locked { pitch: job.surface.pitch, bits: job.surface.bits })?;
        return Ok(0);
    }
    let image = Image { format: picture.format, width: found.width, height: found.height, pitch: picture.format.row_bytes(found.width), bytes: &picture.bytes };
    paint(state, job.surface, image, filter, job.ask.key)?;
    Ok(0)
}

/// `size` の画像 `picture` を、大きさを変えずに塊の形式 `codec` の面に書く。
///
/// 同じ形式で辺が 4 の倍数の段は塊をそのまま写し、そうでなければ色にしてから塊にする (guest/d3dxtexdxt.golden)。
pub(super) fn paint_blocks(state: &mut Math<'_>, job: &Job, (codec, filter): (Codec, Filter), (size, picture): (Size<u32>, &Bitmap)) -> Result<(), Halt> {
    let surface = job.surface;
    if (surface.width, surface.height) != (size.width, size.height) || job.ask.key != 0 {
        return Err(refused(D3dx9Case::UnmeasuredBlockLoad));
    }
    let control = control(state)?;
    let made = blocks_made(control, (codec, filter.dither), size, (picture.blocks, picture.format, &picture.bytes))?;
    write_rows(&mut state.guest, &made, host_len(codec.row_bytes(size.width)), Locked { pitch: surface.pitch, bits: surface.bits })
}

/// 索引を持つ面に、大きさを変えずにパレットの画像を書く。
pub(super) fn paint_indices(state: &mut Math<'_>, job: &Job, found: &Info, picture: &Bitmap) -> Result<(), Halt> {
    let surface = job.surface;
    let Some(indexed) = picture.indexed.as_ref().filter(|_| (surface.width, surface.height) == (found.width, found.height)) else {
        return Err(refused(D3dx9Case::UnmeasuredPaletteChoice));
    };
    let (made, texel) = if surface.format == P8 { (indexed.p8().to_vec(), 1) } else { (indexed.a8p8(job.ask.key), 2) };
    write_rows(&mut state.guest, &made, host_len(Stride { base: 0, step: texel }.at(surface.width)), Locked { pitch: surface.pitch, bits: surface.bits })
}

/// 上の段のロックした画素を `mip_filter` で下の段に書く。
pub(super) fn paint_upper(state: &mut Math<'_>, job: &Job) -> Result<u32, Halt> {
    let Ok((found, _)) = picture(state, &job.ask, Place { face: job.face, level: 0 })? else { return Err(refused(D3dx9Case::UnreadableImage)) };
    let asked = MipFilter::read(found, job.ask.mip_filter).filter;
    let filter = if asked == DEFAULT { filter_of(BOX)? } else { filter_of(asked)? };
    let Some(filter) = filter else { return Ok(INVALIDCALL) };
    let upper = job.upper;
    if matches!(upper.format, P8 | A8P8) {
        return Err(refused(D3dx9Case::UnmeasuredPaletteChoice));
    }
    let format = format_of(upper.format)?;
    let line = format.row_bytes(upper.width);
    let rows = Rows { pitch: upper.pitch, line, height: upper.height };
    let length = Slices { rows, pitch: upper.slice, depth: upper.depth }.length().ok_or(refused(D3dx9Case::UnmeasuredRect))?;
    let bytes = state.guest.read_vec(Va::new(upper.bits), host_len(length))?;
    let image = Image { format, width: upper.width, height: upper.height, pitch: upper.pitch, bytes: &bytes };
    if job.ask.shape == Shape::Volume {
        let source = Solid { slice: image, depth: upper.depth, slice_pitch: upper.slice };
        let cells = Cells { size: Size { width: job.surface.width, height: job.surface.height }, depth: job.surface.depth };
        if filter.unpinned(Cells { size: Size { width: upper.width, height: upper.height }, depth: upper.depth }, cells) {
            return Err(refused(D3dx9Case::UnmeasuredFilter));
        }
        let made = rules::load_solid(source, format, cells, filter, 0).ok_or(broken("読む画素が足りない"))?;
        paint_solid(state, job.surface, &made, format.row_bytes(job.surface.width))?;
        return Ok(0);
    }
    paint(state, job.surface, image, filter, 0)?;
    Ok(0)
}

fn control(state: &Math<'_>) -> Result<u16, Halt> {
    state.cpu.as_deref().map(|cpu| cpu.fpu.control()).ok_or(broken("呼んだスレッドの状態が無い"))
}
