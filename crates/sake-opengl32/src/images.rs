//! ゲストのメモリの画像を出し入れする関数 (glReadPixels・glDrawPixels・glBitmap)。

use sake_gl::frame::read::Stretch;
use sake_geom::Size;
use sake_gl::texture::upload::Elements;
use sake_geom::Span;
use sake_gl::memory::{Bits, Places, Twice, span_length};
use sake_num::{Absent, OrAbsent};
use sake_gl::error::GlError;
use sake_gl::frame::Bounds;
use sake_gl::frame::draw::{Brush, Stamp};
use sake_gl::frame::pen::writable;
use sake_gl::frame::read::{Overlap, Reader};
use sake_gl::image::{Direction, Image, Packing, Piece, PixelFormat};
use sake_gl::number::{index, word};
use sake_gl::order::{Bitmap, Kept, Order, Picture};
use sake_gl::pixel::Store;
use sake_gl::transfer::Change;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{Guest as _, write_bytes};
use sake::win::step::{Guest, Halt, ended};
use sake_gl::image::read;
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

/// メモリの障害を access violation の答えにし、他の失敗は `api` の実行の終わりにする。
///
/// # 契約
/// - 拒む: 障害でない失敗は `End`
/// - 後: 成功の値か、答え @test(sake::guests glfault::the_default_host_matches_windows)
pub(super) fn raised<T>(ctx: &Ctx<'_, '_, Opengl32>, api: &'static str, result: Result<T, Halt>) -> Result<Result<T, Reply>, End> {
    match result {
        Ok(value) => Ok(Ok(value)),
        Err(Halt::Fault(fault)) => Ok(ctx.or_raise(Err(fault))),
        Err(halt) => Err(ended(api, halt)),
    }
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
    let part = {
        let (process, env) = (ctx.process(), ctx.env());
        let mut guest = Guest::new(env, process);
        let mut pixels = match from {
            Pixels::Guest(store, base) => read::Pixels::Guest(*store, *base, &mut guest),
            Pixels::Kept(kept) => read::Pixels::Kept(kept),
        };
        pixels.part(piece, group)
    };
    let (bytes, fault) = part.map_err(|halt| ended("glDrawPixels", halt))?;
    let reply = match fault {
        Some(halt) => raised(ctx, "glDrawPixels", Err::<(), _>(halt))?.err(),
        None => None,
    };
    Ok((bytes, reply))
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
        let start = piece.address(out);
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
