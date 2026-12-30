//! 絵の貸し出しと画素の置き場所の操作。

use super::*;

/// 番号 `key` の画素を分け合う絵を一つ減らす。
///
/// # 契約
/// - 拒む: [`leave`] の拒むもの、[`discard`] の拒むもの
/// - 後: 絵が無くなれば表から消し、返すものを返す @test(sake::guests gdipshare::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, u32) -> Result<(), End>)]
pub(crate) fn leave_sheet(ctx: &mut Ctx<'_, '_, Gdiplus>, key: u32) -> Result<(), End> {
    let gdiplus = ctx.dll_mut();
    match leave(&mut gdiplus.sheets, &mut gdiplus.pixels, key).map_err(End::Broken)? {
        Some(left) => discard(ctx, left),
        None => Ok(()),
    }
}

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

/// ポインタ `handle` の絵に描くための、その絵だけが使う画素の並びとパレット。
///
/// # 契約
/// - 拒む: [`sole_sheet`] の拒むもの
/// - 後: [`sole_sheet`] の画素。貸し出していれば GenericError の答え @test(sake::guests gdipbusy::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32) -> Result<Result<(Plane, Palette), Reply>, End>)]
pub(crate) fn open_sheet(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<(Plane, Palette), Reply>, End> {
    let key = match sole_sheet(ctx, api, handle)? {
        Ok(key) => key,
        Err(reply) => return Ok(Err(reply)),
    };
    let sheet = sheet_at(ctx, key)?;
    Ok(if sheet.loan.is_some() { Err(Status::GenericError.reply()) } else { Ok((sheet.plane, sheet.palette.clone())) })
}

/// ポインタ `handle` の絵だけが使う画素の番号。写しと分け合っていれば、先に分ける。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、呼び元の画素が [`MOST_SIDE`] を超えれば `HugeImage`
/// - 後: 分け合っていなければ絵の画素の番号のまま。分け合っていれば、貸し出していない新しい画素 (上から並び、パレットは同じ) の番号に替わる。絵が NULL なら InvalidParameter、画素の大きさが無いか確保できなければ GenericError、元の画素に触れられなければ access violation の答え @test(sake::guests gdipshare::the_default_host_matches_windows) @test(sake::guests gdipbusy::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32) -> Result<Result<u32, Reply>, End>)]
pub(crate) fn sole_sheet(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<u32, Reply>, End> {
    let shared = match objects::held_object::<Image>(ctx, api, handle)? {
        Ok(image) => image.sheet,
        Err(status) => return Ok(Err(status.reply())),
    };
    let sheet = sheet_at(ctx, shared)?;
    if sheet.users == 1 {
        return Ok(Ok(shared));
    }
    let (from, palette, resized) = (sheet.plane, sheet.palette.clone(), sheet.resized);
    if from.width > MOST_SIDE || from.height > MOST_SIDE {
        return Err(unsupported(api, GdiplusCase::HugeImage));
    }
    let Some(plane) = fresh_plane(ctx, from.format, (from.width, from.height))? else { return Ok(Err(Status::GenericError.reply())) };
    let copied = abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut row = vec![0; plane.span(plane.width)];
        for y in 0..plane.height {
            memory.read(from.place(0, y).0, &mut row)?;
            memory.write(plane.place(0, y).0, &row)?;
        }
        Ok(())
    })?;
    if let Err(reply) = ctx.or_raise(copied) {
        return Ok(Err(reply));
    }
    let key = add_sheet(ctx, api, (plane, palette, true))?;
    sheet_mut(ctx, key)?.resized = resized;
    leave_sheet(ctx, shared)?;
    match objects::held_mut::<Image>(ctx, api, handle)? {
        Ok(image) => {
            image.sheet = key;
            Ok(Ok(key))
        }
        Err(status) => Ok(Err(status.reply())),
    }
}
