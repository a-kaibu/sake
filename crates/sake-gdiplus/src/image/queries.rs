//! 絵の大きさと色とパレットを尋ねる関数。

use super::*;

/// `GdipGetImageDimension(絵, 幅の出力先, 高さの出力先)`。
///
/// # 契約
/// - 拒む: [`sheet::held_sheet`] の拒むもの、kome の失敗なら `End`
/// - 後: どれかが NULL なら InvalidParameter、他は最も近い REAL に直した幅と高さを書いて Ok @test(sake::guests gdipbmp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_dimension(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, width, height): (GpImage, Va, Va)) -> Result<Reply, End> {
    if width.get() == 0 || height.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let plane = match sheet::held_sheet(ctx, "GdipGetImageDimension", image.0)? {
        Ok(sheet) => sheet.plane,
        Err(status) => return Ok(status.reply()),
    };
    for (out, side) in [(width, plane.width), (height, plane.height)] {
        if let Err(reply) = ctx.write_or_raise(out, &whole(side).bits().to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Status::Ok.reply())
}

/// `GdipGetImageFlags(絵, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_sheet`] の拒むもの
/// - 後: [`tell_sheet`] の答えで、[`PixelFormat::image_flags`] @test(sake::guests gdipbmp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
pub(super) fn get_flags(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out): (GpImage, Va)) -> Result<Reply, End> {
    tell_sheet(ctx, "GdipGetImageFlags", (image.0, out), |sheet| sheet.source.map(|source| source.flags).absent(Absent::Unset, sheet.plane.format.image_flags()))
}

/// `GdipGetImageHeight(絵, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_sheet`] の拒むもの
/// - 後: [`tell_sheet`] の答えで、高さ @test(sake::guests gdipbmp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
pub(super) fn get_height(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out): (GpImage, Va)) -> Result<Reply, End> {
    tell_sheet(ctx, "GdipGetImageHeight", (image.0, out), |sheet| sheet.plane.height)
}

/// `GdipGetImagePalette(絵, 出力先, 大きさ)`。
///
/// # 契約
/// - 拒む: [`sheet::held_sheet`] の拒むもの、kome の失敗なら `End`
/// - 後: 絵か出力先が NULL か、大きさ (符号の無い数) が [`palette_bytes`] より小さければ InvalidParameter で、出力先に触れない。色があれば、大きくても InvalidParameter。他は印・数・色を書いて Ok で、色が無ければ数の 0 だけを書く @test(sake::guests gdipbmp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_palette(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out, size): (GpImage, Va, DataLength)) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let palette = match sheet::held_sheet(ctx, "GdipGetImagePalette", image.0)? {
        Ok(sheet) => &sheet.palette,
        Err(status) => return Ok(status.reply()),
    };
    let (room, needed) = (host_len(size.0), palette_bytes(palette.colors.len()));
    if room < needed || (room > needed && !palette.colors.is_empty()) {
        return Ok(Status::InvalidParameter.reply());
    }
    let Ok(count) = u32::try_from(palette.colors.len()) else { return Err(sheet::lost()) };
    let (at, words) = if count == 0 { (out.wrapping_add(4), vec![0]) } else { (out, [palette.flags, count].into_iter().chain(palette.colors.iter().copied()).collect()) };
    let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    Ok(Reply::after(ctx.write_or_raise(at, &bytes)?, Status::Ok.reply()))
}

/// `GdipGetImagePaletteSize(絵, 出力先)`。
///
/// # 契約
/// - 拒む: [`sheet::held_sheet`] の拒むもの、kome の失敗なら `End`
/// - 後: 絵か出力先が NULL なら InvalidParameter、他は [`palette_bytes`] を書いて Ok @test(sake::guests gdipbmp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
pub(super) fn get_palette_size(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out): (GpImage, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetImagePaletteSize";
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let size = match sheet::held_sheet(ctx, API, image.0)? {
        Ok(sheet) => palette_bytes(sheet.palette.colors.len()),
        Err(status) => return Ok(status.reply()),
    };
    let Ok(size) = u32::try_from(size) else { return Err(sheet::lost()) };
    Ok(Reply::after(ctx.write_or_raise(out, &size.to_le_bytes())?, Status::Ok.reply()))
}

/// `GdipGetImagePixelFormat(絵, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_sheet`] の拒むもの
/// - 後: [`tell_sheet`] の答えで、色の並びの番号 @test(sake::guests gdipbmp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
pub(super) fn get_format(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out): (GpImage, Va)) -> Result<Reply, End> {
    tell_sheet(ctx, "GdipGetImagePixelFormat", (image.0, out), |sheet| sheet.plane.format.code())
}

/// `GdipGetImageType(絵, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_sheet`] の拒むもの
/// - 後: [`tell_sheet`] の答えで、1 (ImageTypeBitmap) @test(sake::guests gdipbmp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
pub(super) fn get_type(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out): (GpImage, Va)) -> Result<Reply, End> {
    tell_sheet(ctx, "GdipGetImageType", (image.0, out), |_| BITMAP)
}

/// `GdipGetImageWidth(絵, 出力先)`。
///
/// # 契約
/// - 拒む: [`tell_sheet`] の拒むもの
/// - 後: [`tell_sheet`] の答えで、幅 @test(sake::guests gdipbmp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
pub(super) fn get_width(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, out): (GpImage, Va)) -> Result<Reply, End> {
    tell_sheet(ctx, "GdipGetImageWidth", (image.0, out), |sheet| sheet.plane.width)
}

/// `GdipSetImagePalette(絵, パレット)`。
///
/// # 契約
/// - 拒む: [`sheet::sole_sheet`] の拒むもの、kome の失敗なら `End`
/// - 後: 絵かパレットが NULL か、色の数が 1 から 256 でなければ InvalidParameter。他は [`sheet::sole_sheet`] で画素を分け、色の並びと色の数を照らさず、貸し出していても替えて Ok @test(sake::guests gdipbmp::the_default_host_matches_windows) @test(sake::guests gdipshare::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpImage, Va)) -> Result<Reply, End>)]
pub(super) fn set_palette(ctx: &mut Ctx<'_, '_, Gdiplus>, (image, palette): (GpImage, Va)) -> Result<Reply, End> {
    const API: &str = "GdipSetImagePalette";
    if image.0 == 0 || palette.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let [flags, count] = match ctx.read_or_raise::<[u32; 2]>(palette)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if !(1..=MOST_COLORS).contains(&count) {
        return Ok(Status::InvalidParameter.reply());
    }
    let colors = match objects::read_rows::<1>(ctx, API, (palette.wrapping_add(8), host_len(count)))? {
        Ok(rows) => rows.as_flattened().to_vec(),
        Err(reply) => return Ok(reply),
    };
    let key = match sheet::sole_sheet(ctx, API, image.0)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    sheet::sheet_mut(ctx, key)?.palette = Palette { flags, colors };
    Ok(Status::Ok.reply())
}
