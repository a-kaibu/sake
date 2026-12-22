//! ゲストのメモリの画像を出し入れする関数 (glReadPixels・glDrawPixels・glBitmap)。

use sake_gl::error::GlError;
use sake_gl::frame::Bounds;
use sake_gl::frame::draw::{Brush, Stamp, paints};
use sake_gl::frame::pen::writable;
use sake_gl::frame::read::{Overlap, Reader};
use sake_gl::image::{Direction, Image, Packing, Piece, PixelFormat};
use sake_gl::number::{index, truncated, word};
use sake_gl::raster::Raster;
use sake_gl::transfer::Change;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{Guest, read_vec};
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;

use super::Opengl32;
use super::paint::{Touch, checked, on_surface};

/// 画像を出し入れする関数。
pub static APIS: [Api; 3] = [
    api!(Opengl32, "glBitmap", gl_bitmap),
    api!(Opengl32, "glDrawPixels", gl_draw_pixels),
    api!(Opengl32, "glReadPixels", gl_read_pixels),
];

/// 画像の先頭 `base` からの、一行の一部 `piece` の番地。
///
/// # 契約
/// - 後: 32 ビットで回る足し算の番地 @test(sake::guests gldib::the_default_host_matches_windows)
fn place(base: Va, piece: &Piece) -> Va {
    Va::new(base.get().wrapping_add(word(piece.at & u64::from(u32::MAX))))
}

/// 画像の一行の一部 `piece` のバイト。触れられなければ access violation の答え。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: `piece` の長さのバイト @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 長さは [`Image::piece`] が決める
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Va, &Piece) -> Result<Result<Vec<u8>, Reply>, End>)]
fn bytes_of(ctx: &mut Ctx<'_, '_, Opengl32>, base: Va, piece: &Piece) -> Result<Result<Vec<u8>, Reply>, End> {
    let at = ctx.at();
    let process = ctx.process();
    read_vec(process, ctx.env(), place(base, piece), index(word(piece.len))).or_raise(at)
}

/// # 契約
/// - 拒む: 描く先の画素を読めなければ `End`。触れられない画像は access violation
/// - 後: いつも 0。引数の誤りは [`Image::new`]、他は窓の中の画素だけを画像に書く @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画像を読み書きする途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (i32, i32, i32, i32, u32, u32, Va)) -> Result<Reply, End>)]
fn gl_read_pixels(ctx: &mut Ctx<'_, '_, Opengl32>, (x, y, width, height, format, kind, out): (i32, i32, i32, i32, u32, u32, Va)) -> Result<Reply, End> {
    let done = Ok(Reply::Return(0));
    let Some((image, store)) = checked(ctx, |context| Ok((Image::new([width, height], format, kind, Direction::Read, context.format.kind)?, context.pack))) else { return done };
    let made = on_surface(ctx, "glReadPixels", Touch::Read, |context, frame| {
        let (wide, high) = frame.size();
        let (columns, rows) = (Overlap::new(x, image.width, wide), Overlap::new(y, image.height, high));
        let reader = Reader { frame, side: context.groups.read, change: Change { transfer: &context.groups.transfer, maps: &context.maps } };
        let window = columns.window..columns.window.saturating_add(columns.count);
        (0..if columns.count == 0 { 0 } else { rows.count })
            .map(|row| {
                let piece = image.piece(&store, rows.image.saturating_add(row), columns.image, columns.count);
                // 一画素が一ビットの画像は、同じバイトの他のビットを残すので、書いてよい所と値の二つを作る。
                let fill = |byte: u8| {
                    let mut bytes = vec![byte; index(word(piece.len))];
                    reader.row(&image, &store, rows.window.saturating_add(row), window.clone(), &mut bytes, piece.bit);
                    bytes
                };
                (piece, fill(0), if image.packing == Packing::Bits { fill(u8::MAX) } else { Vec::new() })
            })
            .collect::<Vec<_>>()
    })?;
    for (piece, mut bytes, kept) in made.unwrap_or_default() {
        if !kept.is_empty() {
            let held = match bytes_of(ctx, out, &piece)? {
                Ok(held) => held,
                Err(reply) => return Ok(reply),
            };
            // 二つの値の違うビットは、画素の無いビット。
            for ((byte, kept), held) in bytes.iter_mut().zip(kept).zip(held) {
                *byte |= kept & !*byte & held;
            }
        }
        if let Err(reply) = ctx.write_or_raise(place(out, &piece), &bytes)? {
            return Ok(reply);
        }
    }
    done
}

/// 今の文脈の、画像を描く所: ラスタの位置と、画素の拡大と、面の書ける範囲。
///
/// # 契約
/// - 拒む: 今の文脈が無いか、ラスタの位置が使えなければ `None`
/// - 後: 今の状態の値 @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
fn brushed(ctx: &mut Ctx<'_, '_, Opengl32>) -> Option<(Raster, [f32; 2], Bounds)> {
    let thread = ctx.thread();
    let (context, frame) = ctx.dll_mut().stage(thread)?;
    let raster = context.groups.current.raster;
    raster.valid.then(|| (raster, context.groups.transfer.zoom, writable(frame, &context.groups)))
}

/// 画像 `image` の、置き方 `stamp` で描く所のある行と、その行の画素の続きのバイト。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 下の行からの (行の番号、バイト、初めの画素のビット)。触れられなければ access violation の答え @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 行と列は置き方が決める
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &Image, &sake_gl::pixel::Store, &Stamp, Va) -> Result<Result<Vec<(u32, Vec<u8>, u8)>, Reply>, End>)]
fn image_rows(ctx: &mut Ctx<'_, '_, Opengl32>, image: &Image, store: &sake_gl::pixel::Store, stamp: &Stamp, from: Va) -> Result<Result<Vec<(u32, Vec<u8>, u8)>, Reply>, End> {
    let columns = stamp.across.reach(image.width);
    let mut rows = Vec::new();
    if columns.is_empty() {
        return Ok(Ok(rows));
    }
    for row in stamp.up.reach(image.height).filter(|row| !stamp.up.cells(*row).is_empty()) {
        let piece = image.piece(store, row, columns.start, columns.end.saturating_sub(columns.start));
        match bytes_of(ctx, from, &piece)? {
            Ok(bytes) => rows.push((row, bytes, piece.bit)),
            Err(reply) => return Ok(Err(reply)),
        }
    }
    Ok(Ok(rows))
}

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`。触れられない画像は access violation
/// - 後: いつも 0。引数の誤りは [`Image::new`]、ラスタの位置が使えなければ何もせず、他は画像を位置に描く @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画像を読むか、描く先を読み書きする途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (i32, i32, u32, u32, Va)) -> Result<Reply, End>)]
fn gl_draw_pixels(ctx: &mut Ctx<'_, '_, Opengl32>, (width, height, format, kind, from): (i32, i32, u32, u32, Va)) -> Result<Reply, End> {
    let done = Ok(Reply::Return(0));
    let Some((image, store)) = checked(ctx, |context| Ok((Image::new([width, height], format, kind, Direction::Draw, context.format.kind)?, context.unpack))) else { return done };
    let Some((raster, zoom, bounds)) = brushed(ctx) else { return done };
    let [x, y, _] = raster.window;
    let stamp = Stamp::new([x, y], zoom, image.format == PixelFormat::DepthComponent, bounds);
    let rows = match image_rows(ctx, &image, &store, &stamp, from)? {
        Ok(rows) => rows,
        Err(reply) => return Ok(reply),
    };
    on_surface(ctx, "glDrawPixels", Touch::Draw, |context, frame| {
        let columns = stamp.across.reach(image.width);
        let change = Change { transfer: &context.groups.transfer, maps: &context.maps };
        let mut brush = Brush::new(frame, &context.groups);
        for (row, bytes, bit) in &rows {
            let paints = paints(&image, &store, &change, context.format.kind, bytes, *bit, columns.end.saturating_sub(columns.start));
            brush.row(&stamp, columns.start, &paints, stamp.up.cells(*row));
        }
    })?;
    done
}

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`。触れられない画像は access violation
/// - 後: いつも 0。負の大きさは GL_INVALID_VALUE、ラスタの位置が使えなければ何もせず、他は立っているビットの画素をラスタの色で描いて、位置を動かす。画像が NULL か空なら動かすだけ @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画像を読むか、描く先を読み書きする途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (i32, i32, f32, f32, f32, f32, Va)) -> Result<Reply, End>)]
fn gl_bitmap(ctx: &mut Ctx<'_, '_, Opengl32>, (width, height, left, bottom, right, up, from): (i32, i32, f32, f32, f32, f32, Va)) -> Result<Reply, End> {
    let done = Ok(Reply::Return(0));
    let size = |side: i32| u32::try_from(side).map_err(|_| GlError::InvalidValue);
    let Some((image, store)) = checked(ctx, |context| Ok((Image { width: size(width)?, height: size(height)?, format: PixelFormat::ColorIndex, packing: Packing::Bits }, context.unpack))) else { return done };
    let Some((raster, _, bounds)) = brushed(ctx) else { return done };
    let [x, y, ..] = raster.shown;
    let stamp = Stamp::plain([(x - left).floor(), (y - bottom).floor()].map(truncated), bounds);
    if from.get() != 0 {
        let rows = match image_rows(ctx, &image, &store, &stamp, from)? {
            Ok(rows) => rows,
            Err(reply) => return Ok(reply),
        };
        on_surface(ctx, "glBitmap", Touch::Draw, |context, frame| {
            let mut brush = Brush::new(frame, &context.groups);
            for (row, bytes, bit) in &rows {
                brush.bits(&stamp, &store, stamp.across.reach(image.width), (bytes, *bit), stamp.up.cells(*row));
            }
        })?;
    }
    let thread = ctx.thread();
    if let Some(context) = ctx.dll_mut().current_state(thread) {
        context.groups.current.raster.advance([right, up]);
    }
    done
}
