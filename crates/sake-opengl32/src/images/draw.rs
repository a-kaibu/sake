//! 画像を画面へ描く関数。

use sake_gl::image::read::Drafted;

use super::*;
use super::super::view::view;

/// 一ビットずつの画像。
///
/// # 契約
/// - 拒む: 負の大きさは [`GlError::InvalidValue`]
/// - 後: 幅と高さが `size` の画像 @test(sake::guests gldib::the_default_host_matches_windows)
pub(super) fn bits_of(size: [i32; 2]) -> Result<Image, GlError> {
    let [width, height] = size;
    let (Ok(width), Ok(height)) = (u32::try_from(width), u32::try_from(height)) else { return Err(GlError::InvalidValue) };
    Ok(Image { width, height, format: PixelFormat::ColorIndex, packing: Packing::Bits })
}

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`。触れられない画像は access violation
/// - 後: いつも 0。[`draw_pixels`] を行うか、リストに取っておく @test(sake::guests gldib::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Extent, Extent, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
pub(super) fn gl_draw_pixels(ctx: &mut Ctx<'_, '_, Opengl32>, (Extent(width), Extent(height), GlEnum(format), GlEnum(kind), from): (Extent, Extent, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let picture = Picture { size: [width, height], format, kind };
    let drafted = view(ctx).drafted(from, |context| Image::new(picture.size.into(), Elements { format, kind }, Direction::Draw, context.format.kind));
    match raised(ctx, "glDrawPixels", drafted)? {
        Ok(Drafted::Keep(kept)) => submit(ctx, Order::DrawPixels(picture, kept)),
        Ok(Drafted::Direct(store)) => draw_pixels(ctx, picture, &Pixels::Guest(store, from)),
        Ok(Drafted::Nothing) => Ok(Reply::Return(0)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`。触れられない画像は access violation
/// - 後: いつも 0。[`draw_bits`] を行うか、リストに取っておく @test(sake::guests gldib::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Extent, Extent, f32, f32, f32, f32, Va)) -> Result<Reply, End>)]
pub(super) fn gl_bitmap(ctx: &mut Ctx<'_, '_, Opengl32>, (Extent(width), Extent(height), left, bottom, right, up, from): (Extent, Extent, f32, f32, f32, f32, Va)) -> Result<Reply, End> {
    let bitmap = Bitmap { size: [width, height], origin: [left, bottom], step: [right, up] };
    let drafted = view(ctx).drafted(from, |_| bits_of(bitmap.size));
    match raised(ctx, "glBitmap", drafted)? {
        Ok(Drafted::Keep(kept)) => submit(ctx, Order::DrawBits(bitmap, kept)),
        Ok(Drafted::Direct(store)) => draw_bits(ctx, bitmap, &Pixels::Guest(store, from)),
        Ok(Drafted::Nothing) => Ok(Reply::Return(0)),
        Err(reply) => Ok(reply),
    }
}

/// 画像 `picture` の画素 `from` を、ラスタの位置に描く (glDrawPixels)。
///
/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`。触れられない画像は access violation
/// - 後: いつも 0。引数の誤りは [`Image::new`]、ラスタの位置が使えなければ何もせず、他は画像を位置に描く。触れられない番地があれば、その前の画素までを描く @test(sake::guests gldib::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Picture, &Pixels) -> Result<Reply, End>)]
pub(crate) fn draw_pixels(ctx: &mut Ctx<'_, '_, Opengl32>, Picture { size, format, kind }: Picture, from: &Pixels<'_>) -> Result<Reply, End> {
    let done = Ok(Reply::Return(0));
    let Some(image) = checked(ctx, |context| Image::new(size.into(), Elements { format, kind }, Direction::Draw, context.format.kind)) else { return done };
    let store = from.store();
    let Some(Spot { window: [_, y, _], shown: [x, ..], zoom, bounds }) = brushed(ctx) else { return done };
    let stamp = Stamp::new([f64::from(x), y], zoom, image.format == PixelFormat::DepthComponent, bounds);
    let (rows, stopped) = image_rows(ctx, &image, &stamp, from)?;
    on_surface(ctx, "glDrawPixels", Touch::Draw, |Stage { context, shared, frame }| {
        context.settle(shared);
        let columns = stamp.across.reach(image.width);
        let change = context.change();
        let mut brush = Brush::new(frame, &context.groups, context.cloths(shared));
        for (row, bytes, bit) in &rows {
            let paints = change.paints(&image, &store, context.format.kind, bytes, *bit, span_length(&columns));
            brush.row(&stamp, columns.start, &paints, stamp.up.cells(*row));
        }
    })?;
    Ok(stopped.absent(Absent::NotFound, Reply::Return(0)))
}

/// 一ビットずつの画像 `bitmap` のビット `from` を、ラスタの色で描く (glBitmap)。
///
/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`。触れられない画像は access violation
/// - 後: いつも 0。負の大きさは GL_INVALID_VALUE、ラスタの位置が使えなければ何もせず、他は立っているビットの画素をラスタの色で描いて、位置を動かす。描く所の無い画像は読まずに動かすだけ @test(sake::guests gldib::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Bitmap, &Pixels) -> Result<Reply, End>)]
pub(crate) fn draw_bits(ctx: &mut Ctx<'_, '_, Opengl32>, bitmap: Bitmap, from: &Pixels<'_>) -> Result<Reply, End> {
    let Bitmap { size, step, .. } = bitmap;
    let done = Ok(Reply::Return(0));
    let Some(image) = checked(ctx, |_| bits_of(size)) else { return done };
    let store = from.store();
    let Some(Spot { shown: [x, y, ..], bounds, .. }) = brushed(ctx) else { return done };
    let stamp = bitmap.stamp([x, y], bounds);
    let (rows, stopped) = image_rows(ctx, &image, &stamp, from)?;
    if let Some(reply) = stopped {
        return Ok(reply);
    }
    on_surface(ctx, "glBitmap", Touch::Draw, |Stage { context, shared, frame }| {
        context.settle(shared);
        let mut brush = Brush::new(frame, &context.groups, context.cloths(shared));
        for (row, bytes, bit) in &rows {
            brush.bits(&stamp, &store, stamp.across.reach(image.width), (bytes, *bit), stamp.up.cells(*row));
        }
    })?;
    let thread = ctx.thread();
    if let Some((context, _)) = ctx.dll_mut().driver.current_state(thread) {
        context.groups.current.raster.advance(step);
    }
    done
}
