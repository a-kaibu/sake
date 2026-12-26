//! ゲストのメモリの画像を出し入れする関数 (glReadPixels・glDrawPixels・glBitmap)。

use sake_num::{Absent, OrAbsent};
use sake_cpu::exec::MemFault;
use sake_gl::error::GlError;
use sake_gl::frame::Bounds;
use sake_gl::frame::draw::{Brush, Stamp};
use sake_gl::frame::pen::writable;
use sake_gl::frame::read::{Overlap, Reader};
use sake_gl::image::{Direction, Image, Packing, Piece, PixelFormat};
use sake_gl::number::{index, truncated, word};
use sake_gl::pixel::Store;
use sake_gl::transfer::Change;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{Guest, read_vec, write_bytes};
use sake::win::api::{Api, api};
use sake::win::args::{Coord, Extent, GlEnum};
use sake::win::ctx::Ctx;

use super::Opengl32;
use super::contexts::Stage;
use super::paint::{Touch, checked, fitted, on_surface};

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
pub(super) fn place(base: Va, piece: &Piece) -> Va {
    Va::new(base.get().wrapping_add(word(piece.at & u64::from(u32::MAX))))
}

/// 触れられなかった番地 `fault` の前にある、`start` から `group` バイトずつの続きの長さ。
///
/// # 契約
/// - 後: `group` の倍数 @test(sake::guests glfault::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの番地でも (32 ビットで回る)
fn before(fault: MemFault, start: Va, group: u32) -> u32 {
    let reached = fault.addr.wrapping_sub(start.get());
    reached.checked_rem(group).map(|rest| reached.saturating_sub(rest)).absent(Absent::DividedByZero, 0)
}

/// 読めたバイトと、途中で触れられなかったときの access violation の答え。
pub(super) type Read = (Vec<u8>, Option<Reply>);

/// 画像の一行の一部 `piece` のバイト。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: `piece` の長さのバイト。途中で触れられなければ、その前の `group` の倍数のバイトと、access violation の答え @test(sake::guests glfault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 長さは [`Image::piece`] が決める
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Va, &Piece, u32) -> Result<(Vec<u8>, Option<Reply>), End>)]
pub(super) fn bytes_of(ctx: &mut Ctx<'_, '_, Opengl32>, base: Va, piece: &Piece, group: u32) -> Result<Read, End> {
    let (process, start) = (ctx.process(), place(base, piece));
    match read_vec(process, ctx.env(), start, index(word(piece.len))).or_fault()? {
        Ok(bytes) => Ok((bytes, None)),
        Err(fault) => {
            // 前の続きも読めなければ、読めたバイトは無い。
            let held = match read_vec(process, ctx.env(), start, index(before(fault, start, group))).or_fault()? {
                Ok(held) => held,
                Err(MemFault { .. }) => Vec::new(),
            };
            Ok((held, ctx.or_raise(Err::<(), _>(fault)).err()))
        }
    }
}

/// 画像の一行の一部 `piece` のバイト。触れられない画素のバイトは `order` の順に読む。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は、初めに触れられない画素の、`order` で初めに触れられないバイトの access violation の答え
/// - 後: `piece` の長さのバイト @test(sake::guests glfault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Va, &Piece, &[u32]) -> Result<Result<Vec<u8>, Reply>, End>)]
pub(super) fn hurried_bytes(ctx: &mut Ctx<'_, '_, Opengl32>, base: Va, piece: &Piece, order: &[u32]) -> Result<Result<Vec<u8>, Reply>, End> {
    let (process, start) = (ctx.process(), place(base, piece));
    let mut fault = match read_vec(process, ctx.env(), start, index(word(piece.len))).or_fault()? {
        Ok(bytes) => return Ok(Ok(bytes)),
        Err(fault) => fault,
    };
    let size = order.iter().fold(0, |last, offset| offset.saturating_add(1).max(last));
    let pixel = start.get().wrapping_add(before(fault, start, size));
    for offset in order {
        if let Err(first) = read_vec(process, ctx.env(), Va::new(pixel.wrapping_add(*offset)), 1).or_fault()? {
            fault = first;
            break;
        }
    }
    Ok(ctx.or_raise(Err(fault)))
}

/// ゲストの `start` へ `bytes` を、`group` バイトずつ先頭から書く。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 全て書ければ `None`。触れられなければ、その前の `group` の倍数のバイトだけを書いて access violation の答え @test(sake::guests glfault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地とバイト列はどの値でも (ゲストのメモリに書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Va, &[u8], u32) -> Result<Option<Reply>, End>)]
pub(super) fn write_part(ctx: &mut Ctx<'_, '_, Opengl32>, start: Va, bytes: &[u8], group: u32) -> Result<Option<Reply>, End> {
    let process = ctx.process();
    let Err(fault) = write_bytes(process, ctx.env(), start, bytes).or_fault()? else { return Ok(None) };
    let reached = bytes.get(..index(before(fault, start, group))).absent(Absent::PastEnd, &[]);
    write_bytes(process, ctx.env(), start, reached).or_none()?;
    Ok(ctx.or_raise(Err::<(), _>(fault)).err())
}

/// 一ビットずつの画像の、一つのバイトへ書く値。
#[derive(Clone, Copy)]
pub(super) struct Bits {
    /// 書くビット。残すビットは 0。
    pub value: u8,
    /// 画素が無いので残すビット。
    pub kept: u8,
}

/// ゲストの `start` へ `bits` を、一バイトずつ先頭から書く。初めのバイトと、残すビットのあるバイトだけを、書く前に読む。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 全て書ければ `None`。触れられなければ、その前のバイトまでを書いて access violation の答え。初めの後の、残すビットの無いバイトは書く違反になる @test(sake::guests glfault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地とビットはどの値でも (ゲストのメモリに書くだけ)
#[flux_rs::spec(fn<I>(&mut Ctx<Opengl32>, Va, I) -> Result<Option<Reply>, End>)]
pub(super) fn write_bits<I: IntoIterator<Item = Bits>>(ctx: &mut Ctx<'_, '_, Opengl32>, start: Va, bits: I) -> Result<Option<Reply>, End> {
    for (at, Bits { value, kept }) in (0..).zip(bits) {
        let to = Va::new(start.get().wrapping_add(at));
        let held = if kept == 0 && at != 0 {
            0
        } else {
            match ctx.read_or_raise::<[u8; 1]>(to)? {
                Ok([held]) => held,
                Err(reply) => return Ok(Some(reply)),
            }
        };
        if let Err(reply) = ctx.write_or_raise(to, &[value | held & kept])? {
            return Ok(Some(reply));
        }
    }
    Ok(None)
}

/// # 契約
/// - 拒む: 描く先の画素を読めなければ `End`。触れられない画像は access violation
/// - 後: いつも 0。引数の誤りは [`Image::new`]、他は窓の中の画素だけを画像に書く。触れられない番地があれば、その前の成分までを書く @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画像を読み書きする途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Coord, Coord, Extent, Extent, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_read_pixels(ctx: &mut Ctx<'_, '_, Opengl32>, (x, y, width, height, format, kind, out): (Coord, Coord, Extent, Extent, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let done = Ok(Reply::Return(0));
    let Some((image, store)) = checked(ctx, |context| Ok((Image::new([width.0, height.0], format.0, kind.0, Direction::Read, context.format.kind)?, context.pack))) else { return done };
    let made = on_surface(ctx, "glReadPixels", Touch::Read, |Stage { context, frame, .. }| {
        let (wide, high) = frame.size();
        let (columns, rows) = (Overlap::new(x.0, image.width, wide), Overlap::new(y.0, image.height, high));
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
    for (piece, bytes, kept) in made.absent_default(Absent::Unset) {
        let start = place(out, &piece);
        let stopped = if kept.is_empty() {
            write_part(ctx, start, &bytes, image.unit(false))?
        } else {
            // 二つの値の違うビットは、画素の無いビット。
            write_bits(ctx, start, bytes.into_iter().zip(kept).map(|(value, filled)| Bits { value, kept: filled & !value }))?
        };
        if let Some(reply) = stopped {
            return Ok(reply);
        }
    }
    done
}

/// 画像を描く所。
struct Spot {
    /// ラスタの位置の、窓の座標。
    window: [f64; 3],
    /// ラスタの位置の、単精度の窓の座標と切り取りの w。
    shown: [f32; 4],
    /// 画素の拡大。
    zoom: [f32; 2],
    /// 面の書ける範囲。
    bounds: Bounds,
}

/// 今の文脈の、画像を描く所。
///
/// # 契約
/// - 拒む: 今の文脈が無いか、ラスタの位置が使えなければ `None`
/// - 後: 今の状態の値 @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 拡大はゲストの渡したどの値でも
#[flux_rs::spec(fn(&mut Ctx<Opengl32>) -> Option<Spot>)]
fn brushed(ctx: &mut Ctx<'_, '_, Opengl32>) -> Option<Spot> {
    let thread = ctx.thread();
    fitted(ctx)?;
    let Stage { context, frame, .. } = ctx.dll_mut().stage(thread)?;
    let raster = context.groups.current.raster;
    let (_, height) = frame.size();
    raster.valid.then(|| Spot { window: raster.window(height), shown: raster.shown(height), zoom: context.groups.transfer.zoom, bounds: writable(frame, &context.groups) })
}

/// 読んだ行: 行の番号、バイト、初めの画素のビット。
type Row = (u32, Vec<u8>, u8);

/// 画像 `image` の、置き方 `stamp` で描く所のある行と、その行の画素の続きのバイト。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 下の行からの行。触れられなければ、その前の画素までと、access violation の答え @test(sake::guests glfault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 行と列は置き方が決める
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &Image, &Store, &Stamp, Va) -> Result<(Vec<(u32, Vec<u8>, u8)>, Option<Reply>), End>)]
fn image_rows(ctx: &mut Ctx<'_, '_, Opengl32>, image: &Image, store: &Store, stamp: &Stamp, from: Va) -> Result<(Vec<Row>, Option<Reply>), End> {
    let columns = stamp.across.reach(image.width);
    let mut rows = Vec::new();
    if columns.is_empty() {
        return Ok((rows, None));
    }
    for row in stamp.up.reach(image.height).filter(|row| !stamp.up.cells(*row).is_empty()) {
        let piece = image.piece(store, row, columns.start, columns.end.saturating_sub(columns.start));
        let (bytes, reply) = bytes_of(ctx, from, &piece, image.unit(true))?;
        rows.push((row, bytes, piece.bit));
        if reply.is_some() {
            return Ok((rows, reply));
        }
    }
    Ok((rows, None))
}

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`。触れられない画像は access violation
/// - 後: いつも 0。引数の誤りは [`Image::new`]、ラスタの位置が使えなければ何もせず、他は画像を位置に描く。触れられない番地があれば、その前の画素までを描く @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画像を読むか、描く先を読み書きする途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Extent, Extent, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_draw_pixels(ctx: &mut Ctx<'_, '_, Opengl32>, (width, height, format, kind, from): (Extent, Extent, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let done = Ok(Reply::Return(0));
    let Some((image, store)) = checked(ctx, |context| Ok((Image::new([width.0, height.0], format.0, kind.0, Direction::Draw, context.format.kind)?, context.unpack))) else { return done };
    let Some(Spot { window: [_, y, _], shown: [x, ..], zoom, bounds }) = brushed(ctx) else { return done };
    let stamp = Stamp::new([f64::from(x), y], zoom, image.format == PixelFormat::DepthComponent, bounds);
    let (rows, stopped) = image_rows(ctx, &image, &store, &stamp, from)?;
    on_surface(ctx, "glDrawPixels", Touch::Draw, |Stage { context, shared, frame }| {
        context.settle(shared);
        let columns = stamp.across.reach(image.width);
        let change = context.change();
        let mut brush = Brush::new(frame, &context.groups, context.cloth(shared));
        for (row, bytes, bit) in &rows {
            let paints = change.paints(&image, &store, context.format.kind, bytes, *bit, columns.end.saturating_sub(columns.start));
            brush.row(&stamp, columns.start, &paints, stamp.up.cells(*row));
        }
    })?;
    Ok(stopped.absent(Absent::NotFound, Reply::Return(0)))
}

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`。触れられない画像は access violation
/// - 後: いつも 0。負の大きさは GL_INVALID_VALUE、ラスタの位置が使えなければ何もせず、他は立っているビットの画素をラスタの色で描いて、位置を動かす。描く所の無い画像は読まずに動かすだけ @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画像を読むか、描く先を読み書きする途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Extent, Extent, f32, f32, f32, f32, Va)) -> Result<Reply, End>)]
fn gl_bitmap(ctx: &mut Ctx<'_, '_, Opengl32>, (width, height, left, bottom, right, up, from): (Extent, Extent, f32, f32, f32, f32, Va)) -> Result<Reply, End> {
    let done = Ok(Reply::Return(0));
    let size = |side: i32| u32::try_from(side).map_err(|_| GlError::InvalidValue);
    let Some((image, store)) = checked(ctx, |context| Ok((Image { width: size(width.0)?, height: size(height.0)?, format: PixelFormat::ColorIndex, packing: Packing::Bits }, context.unpack))) else { return done };
    let Some(Spot { shown: [x, y, ..], bounds, .. }) = brushed(ctx) else { return done };
    let stamp = Stamp::plain([(x - left).floor(), (y - bottom).floor()].map(truncated), bounds);
    let (rows, stopped) = image_rows(ctx, &image, &store, &stamp, from)?;
    if let Some(reply) = stopped {
        return Ok(reply);
    }
    on_surface(ctx, "glBitmap", Touch::Draw, |Stage { context, shared, frame }| {
        context.settle(shared);
        let mut brush = Brush::new(frame, &context.groups, context.cloth(shared));
        for (row, bytes, bit) in &rows {
            brush.bits(&stamp, &store, stamp.across.reach(image.width), (bytes, *bit), stamp.up.cells(*row));
        }
    })?;
    let thread = ctx.thread();
    if let Some((context, _)) = ctx.dll_mut().current_state(thread) {
        context.groups.current.raster.advance([right, up]);
    }
    done
}
