//! 面を呼んで画素を書く。

use super::*;

/// 番地の RECT (左・上・右・下)。
pub(in crate::d3dx9) fn rect_at(ctx: &mut Ctx<'_, '_, D3dx9>, at: Va) -> Result<Result<[u32; 4], Reply>, End> {
    let bytes = match ctx.read_vec_or_raise(at, 16)? {
        Ok(bytes) => bytes,
        Err(raised) => return Ok(Err(raised)),
    };
    let mut rect = [0; 4];
    for (to, from) in rect.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *to = u32::from_le_bytes(*from);
    }
    Ok(Ok(rect))
}

pub(super) fn invoke(ctx: &mut Ctx<'_, '_, D3dx9>, object: u32, slot: u32, rest: Vec<Arg>, job: Job) -> Result<Reply, End> {
    leaf::call_method(ctx, ComObject(object), slot, rest, &Asked::Load(job))
}

pub(in crate::d3dx9) fn word(contents: &[Vec<u8>], block: usize, at: usize) -> Result<u32, End> {
    contents.get(block).and_then(|block| block.as_chunks::<4>().0.get(at)).map(|bytes| u32::from_le_bytes(*bytes)).ok_or(state("面に渡した中身が戻っていない"))
}

/// `job` の待っていた方法が `result` で戻った続き。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていないか、方法の番地を読めなければ `End`
/// - 後: 次の方法の呼び出しか、頼みの答え @test(sake::guests d3dxload::the_default_host_matches_windows)
pub(in crate::d3dx9) fn returned(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let succeeded = result.cast_signed() >= 0;
    let surface = job.request.surface;
    match job.step {
        Step::Described => {
            // GetDesc の失敗は見ない (渡した中身は 0 のまま)。
            let [format, width, height] = [word(contents, 0, 0)?, word(contents, 0, 6)?, word(contents, 0, 7)?];
            let rect = if job.request.to.get() == 0 {
                [0, 0, width, height]
            } else {
                match rect_at(ctx, job.request.to)? {
                    Ok(rect) => rect,
                    Err(raised) => return Ok(raised),
                }
            };
            let [left, top, right, bottom] = rect;
            if left > right || top > bottom || right > width || bottom > height {
                return job.after.done(ctx, INVALIDCALL);
            }
            // 面の全体を書くときは、矩形を渡されていても NULL でロックする。
            let given = if rect == [0, 0, width, height] { Arg::Value(0) } else { Arg::Block(rect.iter().flat_map(|side| side.to_le_bytes()).collect()) };
            let args = vec![Arg::Block(vec![0; 8]), given, Arg::Value(NOSYSLOCK)];
            invoke(ctx, surface, LOCK_RECT, args, Job { step: Step::Locked { target: Target { format, rect } }, ..job })
        }
        Step::Locked { target } => {
            if !succeeded {
                // 実機は一時の面を作って写し直す。
                return Err(unsupported(NAME, D3dx9Case::UnlockableSurface));
            }
            let locked = Locked { pitch: word(contents, 0, 0)?, bits: word(contents, 0, 1)? };
            invoke(ctx, surface, ADD_REF, Vec::new(), Job { step: Step::Held { target, locked }, ..job })
        }
        Step::Held { target, locked } => {
            // 実機は面をロックできると、最後のエラーに ERROR_MOD_NOT_FOUND を残す (guest/d3dxloadfile.golden)。
            ctx.set_last_error(WinError::MOD_NOT_FOUND)?;
            let answer = match store(ctx, job.request, target, locked)? {
                Ok(answer) => answer,
                Err(raised) => return Ok(raised),
            };
            invoke(ctx, surface, UNLOCK_RECT, Vec::new(), Job { step: Step::Unlocked { answer }, ..job })
        }
        Step::Unlocked { answer } => invoke(ctx, surface, RELEASE, Vec::new(), Job { step: Step::Released { answer }, ..job }),
        Step::Released { answer } => job.after.done(ctx, answer),
    }
}

/// ロックした面に画素を直して書く。答えは D3D_OK か、フィルタや形式を拒んだ値。
pub(super) fn store(ctx: &mut Ctx<'_, '_, D3dx9>, request: Request, target: Target, locked: Locked) -> Result<Result<u32, Reply>, End> {
    let filter = match Filter::read(request.filter) {
        Ok(filter) => filter,
        Err(Refused::Invalid) => return Ok(Ok(INVALIDCALL)),
        Err(Refused::Unmeasured) => return Err(unsupported(NAME, D3dx9Case::UnmeasuredFilter)),
    };
    let size = extent(sides(target.rect));
    if let (Pixels::Surface, Some(codec)) = (request.pixels, Codec::from_code(target.format)) {
        return from_surface::store_blocks(ctx, request, (codec, filter), (size, target.rect), locked);
    }
    let made = match request.pixels {
        Pixels::Memory | Pixels::Surface => match from_memory_pixels(ctx, request, target.format, size, filter)? {
            Ok(made) => made,
            Err(answer) => return Ok(answer),
        },
        Pixels::Picture { size: bytes } | Pixels::Read { size: bytes } => match from_picture_pixels(ctx, request, bytes, target.format, size, filter)? {
            Ok(made) => made,
            Err(answer) => return Ok(answer),
        },
    };
    let format = Format::from_code(target.format).ok_or(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceFormat))?;
    let line = host_len(format.row_bytes(size.width));
    // LockRect に矩形を渡したので、番地は矩形の左上を指す。
    Ok(write_rows(ctx, &made, line, (locked.bits, locked.pitch))?.map(|()| 0))
}

/// 直した画素か、書かずに終える呼び出しの答え。
pub(in crate::d3dx9) type Made = Result<Vec<u8>, Result<u32, Reply>>;

/// RECT の語の並び (左・上・右・下) の矩形。
pub(in crate::d3dx9) const fn sides([left, top, right, bottom]: [u32; 4]) -> Rect<u32> {
    Rect { left, top, right, bottom }
}

/// 呼び出し元の画素を、大きさ `size` の形式 `to` に直す。
pub(super) fn from_memory_pixels(ctx: &mut Ctx<'_, '_, D3dx9>, request: Request, to: u32, size: Size<u32>, filter: Filter) -> Result<Made, End> {
    let known = |code: u32| FORMATS.contains(&code);
    if !known(request.format) || !known(to) {
        return Ok(Err(Ok(E_FAIL)));
    }
    if let (Pixels::Surface, Some(codec)) = (request.pixels, Codec::from_code(request.format)) {
        return from_surface::blocks_pixels(ctx, request, codec, to, size, filter);
    }
    let (Some(source), Some(format)) = (Format::from_code(request.format), Format::from_code(to)) else {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceFormat));
    };
    let [left, top, ..] = request.from;
    let Some(Size { width, height }) = signed_extent(sides(request.from)) else {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredRect));
    };
    let bytes = if width == 0 || height == 0 {
        Vec::new()
    } else {
        let row = Stride { base: request.memory.get(), step: request.pitch }.at(top);
        let start = Stride { base: row, step: source.bytes() }.at(left);
        let length = Rows { pitch: request.pitch, line: source.row_bytes(width), height }.length().ok_or(unsupported(NAME, D3dx9Case::UnmeasuredRect))?;
        match ctx.read_vec_or_raise(Va::new(start), host_len(length))? {
            Ok(bytes) => bytes,
            Err(raised) => return Ok(Err(Err(raised))),
        }
    };
    let image = Image { format: source, width, height, pitch: request.pitch, bytes: &bytes };
    Ok(Ok(rules::load(image, format, size, filter, request.key).ok_or(state("読む画素が足りない"))?))
}

/// 画像の矩形の画素を、大きさ `size` の形式 `to` に直す。
pub(super) fn from_picture_pixels(ctx: &mut Ctx<'_, '_, D3dx9>, request: Request, bytes: u32, to: u32, size: Size<u32>, filter: Filter) -> Result<Made, End> {
    if !FORMATS.contains(&to) {
        return Ok(Err(Ok(E_FAIL)));
    }
    let format = Format::from_code(to).ok_or(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceFormat))?;
    let Loaded { info, picture } = match loaded(ctx, request.memory, bytes)? {
        Ok(found) => found,
        Err(reply) => return Ok(Err(Err(reply))),
    };
    let part = Part { from: sides(request.from), width: info.width };
    let made = if let Some(codec) = picture.blocks {
        let control = needs::x87_control(ctx)?;
        let whole = Size { width: info.width, height: info.height };
        let colors = dxt::decode(codec, &picture.bytes, whole, control).ok_or(state("読む画素が足りない"))?;
        let colors = part.cut(&colors, 1).ok_or(state("読む画素が足りない"))?;
        rules::load_colors(Colors { size: part.size(), colors: &colors }, format, size, filter, request.key)
    } else {
        let step = host_len(picture.format.bytes());
        let cut = part.cut(&picture.bytes, step).ok_or(state("読む画素が足りない"))?;
        let within = part.size();
        let image = Image { format: picture.format, width: within.width, height: within.height, pitch: picture.format.row_bytes(within.width), bytes: &cut };
        rules::load(image, format, size, filter, request.key)
    };
    Ok(Ok(made.ok_or(state("読む画素が足りない"))?))
}

/// `made` の行 (一行 `line` バイト) を、行の間が `pitch` の番地 `bits` から書く。
pub(in crate::d3dx9) fn write_rows(ctx: &mut Ctx<'_, '_, D3dx9>, made: &[u8], line: usize, (bits, pitch): (u32, u32)) -> Result<Result<(), Reply>, End> {
    if line == 0 {
        return Ok(Ok(()));
    }
    for (row, pixels) in (0u32..).zip(made.chunks_exact(line)) {
        let at = Stride { base: bits, step: pitch }.at(row);
        if let Err(raised) = ctx.write_or_raise(Va::new(at), pixels)? {
            return Ok(Err(raised));
        }
    }
    Ok(Ok(()))
}
