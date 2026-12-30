//! 画像の大きさを変え、ミップマップを作る。

use sake_gl::image::{Piece, read};
use sake::win::step::{Guest, Halt, ended};

use super::*;

/// gluScaleImage の引数: 形式、入力の幅と高さと型と番地、出力の幅と高さと型と番地。
type Scaling = (GlEnum, GlInt, GlInt, GlEnum, Va, GlInt, GlInt, GlEnum, Va);

/// glBegin と glEnd の外で、今の画素の並び (GL_UNPACK_*・GL_PACK_*)。覚えていた GL の誤りは、取り出されて無くなる。
///
/// # 契約
/// - 後: 文脈が無ければ `None`。間で呼べば GL_INVALID_OPERATION を記録して `None` @test(sake::guests gluimage::the_default_host_matches_windows)
pub(super) fn stores(ctx: &mut Ctx<'_, '_, Opengl32>) -> Option<[Store; 2]> {
    ask(ctx, |context| {
        context.outside()?;
        context.ask_error();
        Ok([context.unpack, context.pack])
    })
}

/// 読めたバイトと、途中で触れられなかったときの access violation の答え。
type Read = (Vec<u8>, Option<Reply>);

/// 並び `store` の番地 `from` の画像の、一行の一部 `piece` のバイト。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: `piece` の長さのバイト。途中で触れられなければ、その前の `group` の倍数のバイトと、access violation の答え @test(sake::guests glfault::the_default_host_matches_windows)
fn bytes_of(ctx: &mut Ctx<'_, '_, Opengl32>, (store, from): (Store, Va), piece: &Piece, group: u32) -> Result<Read, End> {
    let (bytes, fault) = {
        let (process, env) = (ctx.process(), ctx.env());
        let mut guest = Guest::new(env, process);
        read::Pixels::Guest(store, from, &mut guest).part(piece, group).map_err(|halt| ended("glDrawPixels", halt))?
    };
    let reply = match fault {
        Some(Halt::Fault(fault)) => ctx.or_raise(Err::<(), _>(fault)).err(),
        Some(halt) => return Err(ended("glDrawPixels", halt)),
        None => None,
    };
    Ok((bytes, reply))
}

/// 番地 `from` の画像 `image` を、並び `store` で読む。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation の答え、持てない大きさの画像は [`Refusal::Memory`] の答え
/// - 後: 画像の成分 @test(sake::guests gluimage::the_default_host_matches_windows)
pub(super) fn sheet_at(ctx: &mut Ctx<'_, '_, Opengl32>, image: &Image, store: Store, from: Va) -> Result<Result<Sheet, Reply>, End> {
    if (Size2 { width: image.width, height: image.height }).values(image.format.parts().len()).is_none() {
        return Ok(Err(Reply::Return(Refusal::Memory.code())));
    }
    let mut rows = Vec::new();
    for row in 0..image.height {
        let piece = row_piece(image, &store, row);
        let (bytes, stopped) = bytes_of(ctx, (store, from), &piece, image.unit(false))?;
        if let Some(reply) = stopped {
            return Ok(Err(reply));
        }
        rows.push(bytes);
    }
    Ok(Ok(Sheet::read(image, &store, &rows)))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`。触れられない番地は access violation
/// - 後: 0 か [`Refusal::code`]。大きさのどれかが 0 なら何もしない @test(sake::guests gluimage::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Scaling) -> Result<Reply, End>)]
pub(super) fn scale_image(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(format), GlInt(wide), GlInt(high), GlEnum(given), from, GlInt(width), GlInt(height), GlEnum(made), to): Scaling) -> Result<Reply, End> {
    let refused = |refusal: Refusal| Ok(Reply::Return(refusal.code()));
    if [wide, high, width, height].contains(&0) {
        return Ok(Reply::Return(0));
    }
    let (Some(source), Some(target)) = (extent(wide, high), extent(width, height)) else { return refused(Refusal::Value) };
    let (source, target) = match (image_of(Words { format, kind: given }, source), image_of(Words { format, kind: made }, target)) {
        (Ok(source), Ok(target)) => (source, target),
        (Err(refusal), _) | (_, Err(refusal)) => return refused(refusal),
    };
    let Some([unpack, pack]) = stores(ctx) else { return refused(Refusal::Unready) };
    let size = Size2 { width: target.width, height: target.height };
    let read = match sheet_at(ctx, &source, unpack, from)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let Some(scaled) = read.scaled(size) else { return refused(Refusal::Memory) };
    for row in 0..target.height {
        let piece = row_piece(&target, &pack, row);
        let start = piece.address(to);
        // 一画素が一ビットの画像は、他のビットを残すので、今のバイトを読む。
        let old = if target.packing == Packing::Bits {
            let (bytes, stopped) = bytes_of(ctx, (pack, to), &piece, 1)?;
            if let Some(reply) = stopped {
                return Ok(reply);
            }
            bytes
        } else {
            Vec::new()
        };
        if let Some(reply) = write_part(ctx, start, &scaled.written(&target, &pack, row, &old), target.unit(false))? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(0))
}

/// gluBuild*Mipmaps の呼び出し。
#[derive(Clone, Copy)]
pub(super) struct Build {
    /// テクスチャの次元。
    pub(super) target: Target,
    /// テクスチャの語。
    pub(super) word: u32,
    /// 中の形式 (成分の数)。
    pub(super) internal: i32,
    /// 渡す画像の幅と高さ。
    pub(super) size: [i32; 2],
    /// 形式と型の語。
    pub(super) kind: [u32; 2],
    /// 画像の番地。
    pub(super) from: Va,
}

/// 画像を一番近い 2 のべき乗の大きさにして、一画素まで半分にした段を glTexImage で渡す。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。触れられない番地は access violation
/// - 後: 0 か [`Refusal::code`]。段の引数の誤りは glTexImage の誤り @test(sake::guests gluimage::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Build) -> Result<Reply, End>)]
pub(super) fn build(ctx: &mut Ctx<'_, '_, Opengl32>, Build { target, word, internal, size: [wide, high], kind, from }: Build) -> Result<Reply, End> {
    let [format, given] = kind;
    let refused = |refusal: Refusal| Ok(Reply::Return(refusal.code()));
    let source = match extent(wide, high) {
        Some(size) if size.width > 0 && size.height > 0 => size,
        Some(_) | None => return refused(Refusal::Value),
    };
    let source = match image_of(Words { format, kind: given }, source) {
        Ok(image) if !matches!(image.format, PixelFormat::DepthComponent | PixelFormat::StencilIndex) => image,
        Ok(_) => return refused(Refusal::Enum),
        Err(refusal) => return refused(refusal),
    };
    let Some([unpack, _]) = stores(ctx) else { return refused(Refusal::Unready) };
    let whole = Size2 { width: source.width, height: source.height };
    let read = match sheet_at(ctx, &source, unpack, from)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let mut level = read.scaled(whole.rounded(LARGEST));
    for number in 0.. {
        let Some(sheet) = level else { break };
        let image = Image { width: sheet.size.width, height: sheet.size.height, packing: Packing::Elements(Element::UnsignedShort), ..source };
        let rows = (0..).zip(sheet.packed(&image)).map(|(row, bytes)| Row { at: row_piece(&image, &Sheet::PACKED, row).at, bytes }).collect();
        let new = NewLevel { target, word, level: number, internal: internal.cast_unsigned(), size: Size { width: image.width.cast_signed(), height: image.height.cast_signed(), border: 0 } };
        submit(ctx, Order::LoadTexture(new, [format, LEVEL_TYPE], Some(Kept::new(Sheet::PACKED, rows))))?;
        level = sheet.next();
    }
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`。触れられない番地は access violation
/// - 後: [`build`] の、高さが 1 の一次元の形 @test(sake::guests gluimage::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
pub(super) fn build_line(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlInt(internal), GlInt(width), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    build(ctx, Build { target: Target::Line, word, internal, size: [width, 1], kind: [format, kind], from })
}

/// # 契約
/// - 拒む: kome の失敗なら `End`。触れられない番地は access violation
/// - 後: [`build`] の二次元の形 @test(sake::guests gluimage::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
pub(super) fn build_plane(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(word), GlInt(internal), GlInt(width), GlInt(height), GlEnum(format), GlEnum(kind), from): (GlEnum, GlInt, GlInt, GlInt, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    build(ctx, Build { target: Target::Plane, word, internal, size: [width, height], kind: [format, kind], from })
}

/// 負でない幅と高さ。
///
/// # 契約
/// - 後: どちらかが負なら `None` @test(sake::guests gluimage::the_default_host_matches_windows)
pub(super) fn extent(width: i32, height: i32) -> Option<Size2> {
    let (Ok(width), Ok(height)) = (u32::try_from(width), u32::try_from(height)) else { return None };
    Some(Size2 { width, height })
}
