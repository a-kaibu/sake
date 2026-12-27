//! 面を呼ぶ形と、画素を書くこと。

use super::*;

pub(super) fn invoke(ctx: &mut Ctx<'_, '_, D3dx9>, object: u32, slot: u32, rest: Vec<Arg>, job: Job) -> Result<Reply, End> {
    leaf::call_method(ctx, ComObject(object), slot, rest, &Asked::File(job))
}

/// 引数の無い方法を呼び、`step` で待つ。
pub(super) fn plain(ctx: &mut Ctx<'_, '_, D3dx9>, object: u32, slot: u32, step: Step, job: Job) -> Result<Reply, End> {
    invoke(ctx, object, slot, Vec::new(), Job { step, ..job })
}

/// テクスチャの `level` 段目 (立方体は書いている面の) の面か立体を取る。
pub(super) fn surface_level(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, texture: u32, level: u32, step: Step) -> Result<Reply, End> {
    let face = (job.ask.shape == Shape::Cube).then_some(Arg::Value(job.face));
    let args = face.into_iter().chain([Arg::Value(level), Arg::Block(vec![0; 4])]).collect();
    invoke(ctx, texture, GET_SURFACE_LEVEL, args, Job { step, ..job })
}

pub(super) fn describe(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, surface: u32, step: Step) -> Result<Reply, End> {
    let (slot, size) = if job.ask.shape == Shape::Volume { (VOLUME_DESC, VOLUME_DESC_BYTES) } else { (GET_DESC, DESC_BYTES) };
    invoke(ctx, surface, slot, vec![Arg::Block(vec![0; size])], Job { step, ..job })
}

pub(super) fn lock(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, surface: u32, flags: u32, step: Step) -> Result<Reply, End> {
    let (slot, size) = if job.ask.shape == Shape::Volume { (LOCK_BOX, 12) } else { (LOCK_RECT, 8) };
    invoke(ctx, surface, slot, vec![Arg::Block(vec![0; size]), Arg::Value(0), Arg::Value(flags)], Job { step, ..job })
}

/// 面か立体のロックを解く。
pub(super) fn unlock(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, surface: u32, step: Step) -> Result<Reply, End> {
    let slot = if job.ask.shape == Shape::Volume { UNLOCK_BOX } else { UNLOCK_RECT };
    plain(ctx, surface, slot, step, job)
}

pub(super) fn word(contents: &[Vec<u8>], block: usize, at: usize) -> Result<u32, End> {
    contents.get(block).and_then(|block| block.as_chunks::<4>().0.get(at)).map(|bytes| u32::from_le_bytes(*bytes)).ok_or(state("装置に渡した中身が戻っていない"))
}

/// GetDesc の中身を面に入れる。
pub(super) fn described(shape: Shape, surface: Surface, contents: &[Vec<u8>]) -> Result<Surface, End> {
    let (width, height, depth) = if shape == Shape::Volume { (word(contents, 0, 4)?, word(contents, 0, 5)?, word(contents, 0, 6)?) } else { (word(contents, 0, 6)?, word(contents, 0, 7)?, 1) };
    Ok(Surface { format: word(contents, 0, 0)?, width, height, depth, ..surface })
}

/// LockRect か LockBox の中身を面に入れる。ロックできない面は止める。
pub(super) fn locked(shape: Shape, surface: Surface, succeeded: bool, contents: &[Vec<u8>]) -> Result<Surface, End> {
    if !succeeded {
        return Err(unsupported(NAME, D3dx9Case::UnlockableSurface));
    }
    let (slice, bits) = if shape == Shape::Volume { (word(contents, 0, 1)?, word(contents, 0, 2)?) } else { (0, word(contents, 0, 1)?) };
    Ok(Surface { pitch: word(contents, 0, 0)?, slice, bits, ..surface })
}

pub(super) fn format_of(code: u32) -> Result<Format, End> {
    Format::from_code(code).ok_or(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceFormat))
}

/// フィルタの旗を読む。拒む値は `None`。
pub(super) fn filter_of(flags: u32) -> Result<Option<Filter>, End> {
    match Filter::read(flags) {
        Ok(filter) => Ok(Some(filter)),
        Err(Refused::Invalid) => Ok(None),
        Err(Refused::Unmeasured) => Err(unsupported(NAME, D3dx9Case::UnmeasuredFilter)),
    }
}

/// `image` を `surface` のロックした所に直して書く。
pub(super) fn paint(ctx: &mut Ctx<'_, '_, D3dx9>, surface: Surface, image: Image<'_>, filter: Filter, key: u32) -> Result<Result<(), Reply>, End> {
    let format = format_of(surface.format)?;
    let size = Size { width: surface.width, height: surface.height };
    let made = rules::load(image, format, size, filter, key).ok_or(state("読む画素が足りない"))?;
    let line = host_len(format.row_bytes(surface.width));
    write_rows(ctx, &made, line, (surface.bits, surface.pitch))
}

/// 面の間を詰めた `made` を、ロックした立体に書く。
pub(super) fn paint_solid(ctx: &mut Ctx<'_, '_, D3dx9>, surface: Surface, made: &[u8], line: u32) -> Result<Result<(), Reply>, End> {
    let length = Rows { pitch: line, line, height: surface.height }.length().ok_or(unsupported(NAME, D3dx9Case::UnmeasuredRect))?;
    for (z, slice) in (0u32..).zip(made.chunks_exact(host_len(length))) {
        let at = Stride { base: surface.bits, step: surface.slice }.at(z);
        if let Err(raised) = write_rows(ctx, slice, host_len(line), (at, surface.pitch))? {
            return Ok(Err(raised));
        }
    }
    Ok(Ok(()))
}

/// 画像を `filter` で段に書く。
pub(super) fn paint_picture(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Result<u32, Reply>, End> {
    let Some(asked) = filter_of(job.ask.filter)? else { return Ok(Ok(INVALIDCALL)) };
    let filter = if job.ask.shape == Shape::Cube { asked.on_cube_face() } else { asked };
    let Ok((found, picture)) = picture(ctx, job.ask, Place { face: job.face, level: job.level })? else { return Err(unsupported(NAME, D3dx9Case::UnreadableImage)) };
    let solid = job.surface.depth > 1 || found.depth > 1 && job.ask.shape == Shape::Volume;
    if solid && (matches!(job.surface.format, P8 | A8P8) || Codec::from_code(job.surface.format).is_some() || picture.blocks.is_some()) {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredBlockLoad));
    }
    if solid {
        let format = format_of(job.surface.format)?;
        let pitch = picture.format.row_bytes(found.width);
        let slice_pitch = Rows { pitch, line: pitch, height: found.height }.length().ok_or(unsupported(NAME, D3dx9Case::UnmeasuredRect))?;
        let slice = Image { format: picture.format, width: found.width, height: found.height, pitch, bytes: &picture.bytes };
        let source = Solid { slice, depth: found.depth, slice_pitch };
        let cells = Cells { size: Size { width: job.surface.width, height: job.surface.height }, depth: job.surface.depth };
        if filter.unpinned(Cells { size: Size { width: found.width, height: found.height }, depth: found.depth }, cells) {
            return Err(unsupported(NAME, D3dx9Case::UnmeasuredFilter));
        }
        let made = rules::load_solid(source, format, cells, filter, job.ask.key).ok_or(state("読む画素が足りない"))?;
        return Ok(paint_solid(ctx, job.surface, &made, format.row_bytes(job.surface.width))?.map(|()| 0));
    }
    if matches!(job.surface.format, P8 | A8P8) {
        return Ok(paint_indices(ctx, job, &found, &picture)?.map(|()| 0));
    }
    let size = Size { width: found.width, height: found.height };
    if job.ask.shape == Shape::Cube && filter.unpinned_on_face(size, Size { width: job.surface.width, height: job.surface.height }) {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredFilter));
    }
    if let Some(codec) = Codec::from_code(job.surface.format) {
        return Ok(paint_blocks(ctx, job, (codec, filter), (size, &picture))?.map(|()| 0));
    }
    if let Some(codec) = picture.blocks {
        let colors = dxt::decode(codec, &picture.bytes, size, needs::x87_control(ctx)?).ok_or(state("読む画素が足りない"))?;
        let format = format_of(job.surface.format)?;
        let surface = Size { width: job.surface.width, height: job.surface.height };
        let made = rules::load_colors(Colors { size, colors: &colors }, format, surface, filter, job.ask.key).ok_or(state("読む画素が足りない"))?;
        let line = host_len(format.row_bytes(job.surface.width));
        return Ok(write_rows(ctx, &made, line, (job.surface.bits, job.surface.pitch))?.map(|()| 0));
    }
    let image = Image { format: picture.format, width: found.width, height: found.height, pitch: picture.format.row_bytes(found.width), bytes: &picture.bytes };
    Ok(paint(ctx, job.surface, image, filter, job.ask.key)?.map(|()| 0))
}

/// `size` の画像 `picture` を、大きさを変えずに塊の形式 `codec` の面に書く。
///
/// 同じ形式で辺が 4 の倍数の段は塊をそのまま写し、そうでなければ色にしてから塊にする (guest/d3dxtexdxt.golden)。
pub(super) fn paint_blocks(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, (codec, filter): (Codec, Filter), (size, picture): (Size<u32>, &Bitmap)) -> Result<Result<(), Reply>, End> {
    let surface = job.surface;
    if (surface.width, surface.height) != (size.width, size.height) || job.ask.key != 0 {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredBlockLoad));
    }
    let made = blocks_made(ctx, (codec, filter.dither), size, (picture.blocks, picture.format, &picture.bytes))?;
    write_rows(ctx, &made, host_len(codec.row_bytes(size.width)), (surface.bits, surface.pitch))
}

/// `size` の段の画素 (塊の形式 `source` の塊か、`format` の画素) を、塊の形式 `codec` の中身にする。
pub(in crate::d3dx9) fn blocks_made(ctx: &mut Ctx<'_, '_, D3dx9>, (codec, dither): (Codec, bool), size: Size<u32>, (source, format, bytes): (Option<Codec>, Format, &[u8])) -> Result<Vec<u8>, End> {
    if dxt::copied(source, codec, size) {
        return Ok(bytes.to_vec());
    }
    let control = needs::x87_control(ctx)?;
    let colors = match source {
        Some(source) => dxt::decode(source, bytes, size, control),
        None if format == Format::A8R8G8B8 => bytes.as_chunks::<4>().0.iter().map(|pixel| Some(format.decode(pixel))).collect(),
        None => return Err(unsupported(NAME, D3dx9Case::UnmeasuredBlockLoad)),
    };
    let colors = colors.ok_or(state("読む画素が足りない"))?;
    dxt::encode(codec, &colors, size, dither, control).ok_or(unsupported(NAME, D3dx9Case::UnmeasuredBlockLoad))
}

/// 索引を持つ面に、大きさを変えずにパレットの画像を書く。
pub(super) fn paint_indices(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, found: &Info, picture: &Bitmap) -> Result<Result<(), Reply>, End> {
    let surface = job.surface;
    let Some(indexed) = picture.indexed.as_ref().filter(|_| (surface.width, surface.height) == (found.width, found.height)) else {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredPaletteChoice));
    };
    let (made, texel) = if surface.format == P8 { (indexed.p8().to_vec(), 1) } else { (indexed.a8p8(job.ask.key), 2) };
    write_rows(ctx, &made, host_len(Stride { base: 0, step: texel }.at(surface.width)), (surface.bits, surface.pitch))
}

/// 上の段のロックした画素を `mip_filter` で下の段に書く。
pub(super) fn paint_upper(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Result<u32, Reply>, End> {
    let Ok((found, _)) = picture(ctx, job.ask, Place { face: job.face, level: 0 })? else { return Err(unsupported(NAME, D3dx9Case::UnreadableImage)) };
    let asked = MipFilter::read(found, job.ask.mip_filter).filter;
    let filter = if asked == DEFAULT { filter_of(BOX)? } else { filter_of(asked)? };
    let Some(filter) = filter else { return Ok(Ok(INVALIDCALL)) };
    let upper = job.upper;
    if matches!(upper.format, P8 | A8P8) {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredPaletteChoice));
    }
    let format = format_of(upper.format)?;
    let line = format.row_bytes(upper.width);
    let rows = Rows { pitch: upper.pitch, line, height: upper.height };
    let length = Slices { rows, pitch: upper.slice, depth: upper.depth }.length().ok_or(unsupported(NAME, D3dx9Case::UnmeasuredRect))?;
    let bytes = match ctx.read_vec_or_raise(Va::new(upper.bits), host_len(length))? {
        Ok(bytes) => bytes,
        Err(raised) => return Ok(Err(raised)),
    };
    let image = Image { format, width: upper.width, height: upper.height, pitch: upper.pitch, bytes: &bytes };
    if job.ask.shape == Shape::Volume {
        let source = Solid { slice: image, depth: upper.depth, slice_pitch: upper.slice };
        let cells = Cells { size: Size { width: job.surface.width, height: job.surface.height }, depth: job.surface.depth };
        if filter.unpinned(Cells { size: Size { width: upper.width, height: upper.height }, depth: upper.depth }, cells) {
            return Err(unsupported(NAME, D3dx9Case::UnmeasuredFilter));
        }
        let made = rules::load_solid(source, format, cells, filter, 0).ok_or(state("読む画素が足りない"))?;
        return Ok(paint_solid(ctx, job.surface, &made, format.row_bytes(job.surface.width))?.map(|()| 0));
    }
    Ok(paint(ctx, job.surface, image, filter, 0)?.map(|()| 0))
}
