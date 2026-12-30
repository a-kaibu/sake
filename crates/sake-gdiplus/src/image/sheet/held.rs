//! 絵の貸し出しと画素の置き場所の操作。

use super::*;

/// 無くなった画素の後始末をする。
///
/// # 契約
/// - 拒む: ole32 の流れでなければ `End`、返せないブロックなら `End`
/// - 後: 流れの参照を放し、ファイルを閉じ、ブロックを返す @test(sake::guests gdipshare::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, Discard) -> Result<(), End>)]
pub(crate) fn discard(ctx: &mut Ctx<'_, '_, Gdiplus>, Discard { block, source }: Discard) -> Result<(), End> {
    if let Some(source) = source {
        for _ in 0..source.holds {
            needs::count_stream(ctx, "GdipDisposeImage", source.stream, false)?;
        }
        if let Some(file) = source.file {
            needs::close_file(ctx, file);
        }
    }
    match block {
        Some(block) => ctx.heap_return(block, "GdipAlloc のブロック"),
        None => Ok(()),
    }
}

impl Carry<Gdiplus> for Discard {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Gdiplus>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        discard(ctx, self)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(End::Broken(Broken::State("その場で済む画素の後始末の頼みに、後からの知らせが届いた")))
    }
}

/// 並び `format`、幅 `width`、高さ `height` の画素のメモリを確保する。
///
/// # 契約
/// - 拒む: [`Ctx::zeroed`] の拒むもの
/// - 後: 上から 4 の倍数の行の幅で並ぶ、全て 0 の画素。並びに画素の大きさが無いか、幅か高さが 0 か [`MOST_SIDE`] を超えるか、[`packed_size`] が拒めば `None`。確保できなくても `None` で、最後のエラーは ERROR_NOT_ENOUGH_MEMORY @test(sake::guests gdipshare::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, PixelFormat, (u32, u32)) -> Result<Option<Plane>, End>)]
pub(crate) fn fresh_plane(ctx: &mut Ctx<'_, '_, Gdiplus>, format: PixelFormat, (width, height): (u32, u32)) -> Result<Option<Plane>, End> {
    let sides = 1..=MOST_SIDE;
    if !format.has_size() || !sides.contains(&width) || !sides.contains(&height) {
        return Ok(None);
    }
    let Some((stride, size)) = packed_size(format, Size { width, height }) else { return Ok(None) };
    Ok(pixel_block(ctx, size)?.map(|scan0| Plane { format, width, height, stride, scan0 }))
}

/// 画素のブロックを `size` バイト確保する。
///
/// # 契約
/// - 拒む: [`Ctx::zeroed`] の拒むもの
/// - 後: 全て 0 のブロック。確保できなければ `None` で、最後のエラーは ERROR_NOT_ENOUGH_MEMORY @test(sake::guests gdiplock::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, u32) -> Result<Option<u32>, End>)]
pub(crate) fn pixel_block(ctx: &mut Ctx<'_, '_, Gdiplus>, size: u32) -> Result<Option<u32>, End> {
    let Some(block) = ctx.heap_alloc_zeroed(size)? else {
        ctx.set_last_error(WinError::NOT_ENOUGH_MEMORY)?;
        return Ok(None);
    };
    ctx.dll_mut().pixels.insert(block);
    Ok(Some(block))
}
