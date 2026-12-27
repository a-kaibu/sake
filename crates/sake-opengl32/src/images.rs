//! ゲストのメモリの画像を出し入れする関数 (glReadPixels・glDrawPixels・glBitmap)。

use sake_gl::frame::read::Stretch;
use sake_geom::Size;
use sake_gl::texture::upload::Elements;
use sake_geom::Span;
use sake_gl::memory::{Bits, Places, Twice, group_size, span_length};
use sake_num::{Absent, OrAbsent};
use sake_cpu::exec::MemFault;
use sake_gl::context::Context;
use sake_gl::error::GlError;
use sake_gl::frame::Bounds;
use sake_gl::frame::draw::{Brush, Stamp};
use sake_gl::frame::pen::writable;
use sake_gl::frame::read::{Overlap, Reader};
use sake_gl::image::{Direction, Image, Packing, Piece, PixelFormat};
use sake_gl::number::{index, word};
use sake_gl::order::{Bitmap, Kept, Order, Picture, Row as KeptRow};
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
use super::orders::submit;
use super::query::ask_both;
use super::paint::{Touch, checked, fitted, on_surface};

mod spot;

mod draw;

pub(super) use draw::{draw_bits, draw_pixels};
use draw::{gl_bitmap, gl_draw_pixels};
use spot::{Spot, brushed, image_rows};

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
pub(super) const fn place(base: Va, piece: &Piece) -> Va {
    Va::new(Places::bytes(base.get()).wrapped(piece.at))
}

/// 渡された画像の画素のある所と、並び。
#[derive(Clone, Copy)]
pub(super) enum Pixels<'a> {
    /// ゲストのメモリの番地。
    Guest(Store, Va),
    /// リストに取っておいた行。
    Kept(&'a Kept),
}

impl Pixels<'_> {
    /// 画像の並び (GL_UNPACK_*)。
    ///
    /// # 契約
    /// - 後: ゲストのメモリなら渡されたもの、取っておいた行なら読んだときのもの @test(sake::guests gllist::the_default_host_matches_windows)
    pub(super) const fn store(&self) -> Store {
        match self {
            Pixels::Guest(store, _) | Pixels::Kept(Kept { store, .. }) => *store,
        }
    }
}

/// 画像 `image` の全ての行を、並び `store` で番地 `from` から読んで取っておく。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation の答え
/// - 後: 後で番地の代わりに使える行 @test(sake::guests gllist::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &Image, Store, Va) -> Result<Result<Kept, Reply>, End>)]
pub(super) fn keep(ctx: &mut Ctx<'_, '_, Opengl32>, image: &Image, store: Store, from: Va) -> Result<Result<Kept, Reply>, End> {
    let mut rows = Vec::new();
    for row in 0..if image.width == 0 { 0 } else { image.height } {
        let piece = image.piece(&store, row, Span { start: 0, len: image.width });
        let (bytes, stopped) = bytes_of(ctx, &Pixels::Guest(store, from), &piece, 1)?;
        if let Some(reply) = stopped {
            return Ok(Err(reply));
        }
        rows.push(KeptRow { at: piece.at, bytes });
    }
    Ok(Ok(Kept::new(store, rows)))
}

/// 読めたバイトと、途中で触れられなかったときの access violation の答え。
pub(super) type Read = (Vec<u8>, Option<Reply>);

/// 画像の一行の一部 `piece` のバイト。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: `piece` の長さのバイト。途中で触れられなければ、その前の `group` の倍数のバイトと、access violation の答え @test(sake::guests glfault::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &Pixels, &Piece, u32) -> Result<(Vec<u8>, Option<Reply>), End>)]
pub(super) fn bytes_of(ctx: &mut Ctx<'_, '_, Opengl32>, from: &Pixels<'_>, piece: &Piece, group: u32) -> Result<Read, End> {
    let base = match from {
        Pixels::Guest(_, base) => *base,
        Pixels::Kept(kept) => return Ok((kept.bytes(piece).to_vec(), None)),
    };
    let (process, start) = (ctx.process(), place(base, piece));
    match read_vec(process, ctx.env(), start, index(word(piece.len))).or_fault()? {
        Ok(bytes) => Ok((bytes, None)),
        Err(fault) => {
            // 前の続きも読めなければ、読めたバイトは無い。
            let held = match read_vec(process, ctx.env(), start, index(Places { start: start.get(), stride: group }.before(fault.addr))).or_fault()? {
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
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, &Pixels, &Piece, &[u32]) -> Result<Result<Vec<u8>, Reply>, End>)]
pub(super) fn hurried_bytes(ctx: &mut Ctx<'_, '_, Opengl32>, from: &Pixels<'_>, piece: &Piece, order: &[u32]) -> Result<Result<Vec<u8>, Reply>, End> {
    let base = match from {
        Pixels::Guest(_, base) => *base,
        Pixels::Kept(kept) => return Ok(Ok(kept.bytes(piece).to_vec())),
    };
    let (process, start) = (ctx.process(), place(base, piece));
    let mut fault = match read_vec(process, ctx.env(), start, index(word(piece.len))).or_fault()? {
        Ok(bytes) => return Ok(Ok(bytes)),
        Err(fault) => fault,
    };
    let group = Places { start: start.get(), stride: group_size(order) };
    let pixel = Places::bytes(start.get()).at(group.before(fault.addr));
    for offset in order {
        if let Err(first) = read_vec(process, ctx.env(), Va::new(Places::bytes(pixel).at(*offset)), 1).or_fault()? {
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
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Va, &[u8], u32) -> Result<Option<Reply>, End>)]
pub(super) fn write_part(ctx: &mut Ctx<'_, '_, Opengl32>, start: Va, bytes: &[u8], group: u32) -> Result<Option<Reply>, End> {
    let process = ctx.process();
    let Err(fault) = write_bytes(process, ctx.env(), start, bytes).or_fault()? else { return Ok(None) };
    let reached = bytes.get(..index(Places { start: start.get(), stride: group }.before(fault.addr))).absent(Absent::PastEnd, &[]);
    write_bytes(process, ctx.env(), start, reached).or_none()?;
    Ok(ctx.or_raise(Err::<(), _>(fault)).err())
}

/// ゲストの `start` へ `bits` を、一バイトずつ先頭から書く。初めのバイトと、残すビットのあるバイトだけを、書く前に読む。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 全て書ければ `None`。触れられなければ、その前のバイトまでを書いて access violation の答え。初めの後の、残すビットの無いバイトは書く違反になる @test(sake::guests glfault::the_default_host_matches_windows)
#[flux_rs::spec(fn<I>(&mut Ctx<Opengl32>, Va, I) -> Result<Option<Reply>, End>)]
pub(super) fn write_bits<I: IntoIterator<Item = Bits>>(ctx: &mut Ctx<'_, '_, Opengl32>, start: Va, bits: I) -> Result<Option<Reply>, End> {
    for (at, bits) in (0..).zip(bits) {
        let Bits { kept, .. } = bits;
        let to = Va::new(Places::bytes(start.get()).at(at));
        let held = if kept == 0 && at != 0 {
            0
        } else {
            match ctx.read_or_raise::<[u8; 1]>(to)? {
                Ok([held]) => held,
                Err(reply) => return Ok(Some(reply)),
            }
        };
        if let Err(reply) = ctx.write_or_raise(to, &[bits.over(held)])? {
            return Ok(Some(reply));
        }
    }
    Ok(None)
}

/// # 契約
/// - 拒む: 描く先の画素を読めなければ `End`。触れられない画像は access violation
/// - 後: いつも 0。引数の誤りは [`Image::new`]、他は窓の中の画素だけを画像に書く。触れられない番地があれば、その前の成分までを書く @test(sake::guests gldib::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (Coord, Coord, Extent, Extent, GlEnum, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_read_pixels(ctx: &mut Ctx<'_, '_, Opengl32>, (x, y, width, height, format, kind, out): (Coord, Coord, Extent, Extent, GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let done = Ok(Reply::Return(0));
    let Some((image, store)) = checked(ctx, |context| {
        let image = Image::new(Size { width: width.0, height: height.0 }, Elements { format: format.0, kind: kind.0 }, Direction::Read, context.format.kind)?;
        Ok((image, context.pack))
    }) else {
        return done;
    };
    if ask_both(ctx, |context, shared| context.framebuffers.readable(shared, image.format)).is_none() {
        return done;
    }
    let made = on_surface(ctx, "glReadPixels", Touch::Read, |Stage { context, frame, .. }| {
        let (wide, high) = frame.size();
        let (columns, rows) = (Overlap::new(Stretch { origin: x.0, size: image.width }, wide), Overlap::new(Stretch { origin: y.0, size: image.height }, high));
        let reader = Reader { frame, side: context.groups.read, change: Change { transfer: &context.groups.transfer, maps: &context.maps } };
        let window = columns.windows();
        (0..if columns.count == 0 { 0 } else { rows.count })
            .map(|row| {
                let piece = image.piece(&store, rows.image_at(row), Span { start: columns.image, len: columns.count });
                // 一画素が一ビットの画像は、同じバイトの他のビットを残すので、書いてよい所と値の二つを作る。
                let fill = |byte: u8| {
                    let mut bytes = vec![byte; index(word(piece.len))];
                    reader.row(&image, &store, rows.window_at(row), window.clone(), &mut bytes, piece.bit);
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
            write_bits(ctx, start, bytes.into_iter().zip(kept).map(|(zeros, ones)| Twice { zeros, ones }.bits()))?
        };
        if let Some(reply) = stopped {
            return Ok(reply);
        }
    }
    done
}

/// リストを作っている間なら、`image` の答えの画像を番地 `from` から読んで取っておく。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation の答え
/// - 後: 作っていなければ `None`。引数の合わない画像は読まない @test(sake::guests gllist::the_default_host_matches_windows)
#[flux_rs::spec(fn<F>(&mut Ctx<Opengl32>, Va, F) -> Result<Result<Option<Kept>, Reply>, End>)]
pub(super) fn drafted<F: FnOnce(&Context) -> Result<Image, GlError>>(ctx: &mut Ctx<'_, '_, Opengl32>, from: Va, image: F) -> Result<Result<Option<Kept>, Reply>, End> {
    let thread = ctx.thread();
    let Some((context, _)) = ctx.dll_mut().current_state(thread) else { return Ok(Ok(None)) };
    if context.draft.is_none() {
        return Ok(Ok(None));
    }
    let store = context.unpack;
    match image(context) {
        Ok(image) => Ok(keep(ctx, &image, store, from)?.map(Some)),
        // 大きさの決まらない画像は、いつでも同じ誤りになる呼び出しを取っておく。
        Err(error) => Ok(Err(submit(ctx, Order::Raise(error))?)),
    }
}

/// 番地 `from` からの、今の並びの画素。
///
/// # 契約
/// - 拒む: 今の文脈が無ければ `None`
/// - 後: 今の並び (GL_UNPACK_*) と番地 @test(sake::guests gldib::the_default_host_matches_windows)
pub(super) fn pixels_at(ctx: &mut Ctx<'_, '_, Opengl32>, from: Va) -> Option<Pixels<'static>> {
    let thread = ctx.thread();
    ctx.dll_mut().current_state(thread).map(|(context, _)| Pixels::Guest(context.unpack, from))
}
