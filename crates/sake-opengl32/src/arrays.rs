//! 頂点の配列の関数 (glVertexPointer・glDrawArrays など)。要素は、呼び出したときにゲストのメモリから読み、値を渡す呼び出しに直す。

use sake_gl::memory::Places;
use sake_gl::array::{PickKind, calls};
use sake_gl::buffer::{Listing, Source};
use sake_gl::command::Command;
use sake_gl::context::Context;
use sake_gl::error::GlError;
use sake_gl::names::Primitive;
use sake_gl::order::Order;
use sake_gl::range::IndexRange;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::batch;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Coord, Extent, GlEnum, GlInt};
use sake::win::ctx::Ctx;

use super::Opengl32;
use super::cases::Opengl32Case;
use super::lists::read_list;
use super::orders::{submit, taken};
use super::query::ask_both;
use super::view::view;

/// 頂点の配列の関数。
pub static APIS: [Api; 15] = [
    api!(Opengl32, "glArrayElement", gl_array_element),
    api!(Opengl32, "glColorPointer", narrow pure(view) calls::color_pointer),
    api!(Opengl32, "glDisableClientState", narrow pure(view) calls::disable_client_state),
    api!(Opengl32, "glDrawArrays", gl_draw_arrays),
    api!(Opengl32, "glDrawElements", gl_draw_elements),
    api!(Opengl32, "glEdgeFlagPointer", narrow pure(view) calls::edge_flag_pointer),
    api!(Opengl32, "glEnableClientState", narrow pure(view) calls::enable_client_state),
    api!(Opengl32, "glGetPointerv", narrow pure(view) calls::get_pointerv),
    api!(Opengl32, "glIndexPointer", narrow pure(view) calls::index_pointer),
    api!(Opengl32, "glInterleavedArrays", narrow pure(view) calls::interleaved_arrays),
    api!(Opengl32, "glNormalPointer", narrow pure(view) calls::normal_pointer),
    api!(Opengl32, "glPopClientAttrib", narrow pure(view) calls::pop_client_attrib),
    api!(Opengl32, "glPushClientAttrib", narrow pure(view) calls::push_client_attrib),
    api!(Opengl32, "glTexCoordPointer", narrow pure(view) calls::tex_coord_pointer),
    api!(Opengl32, "glVertexPointer", narrow pure(view) calls::vertex_pointer),
];

/// 使う配列の要素 `picks` を、順に読んで呼び出しに直す。並びがバッファにあれば、そのバッファから読む。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。今の文脈が無ければ空、読めない要素は access violation の答え。バッファの中身の外か、写しているバッファの要素は [`Opengl32Case::OutsideBuffer`]
/// - 後: 要素ごとの、値を渡す呼び出し @test(sake::guests glarray::the_default_host_matches_windows) @test(sake::guests gl2buffer::the_default_host_matches_windows)
#[flux_rs::spec(fn<I>(&mut Ctx<Opengl32>, I) -> Result<Result<Vec<Command>, Reply>, End>)]
fn elements<I: Iterator<Item = u32> + Clone>(ctx: &mut Ctx<'_, '_, Opengl32>, picks: I) -> Result<Result<Vec<Command>, Reply>, End> {
    // 要素を読む間、ゲストのメモリと並べて借りるために、バッファを文脈の組から取り出す。
    let Some((arrays, buffers)) = ask_both(ctx, |context, shared| Ok((context.arrays, core::mem::take(&mut shared.buffers)))) else { return Ok(Ok(Vec::new())) };
    let mut outside = false;
    let read = batch(ctx.process(), ctx.env(), |memory| {
        let mut made = Vec::new();
        for pick in picks.clone() {
            let mut source = |from: Source, out: &mut [u8]| {
                let Source { buffer, at } = from;
                if buffer == 0 {
                    return memory.read(Va::new(at), out);
                }
                outside |= !buffers.read(from, out);
                Ok(())
            };
            arrays.element(pick, &mut source, &mut made)?;
        }
        Ok(made)
    });
    ask_both(ctx, |_, shared| {
        shared.buffers = buffers;
        Ok(())
    });
    if outside {
        return Err(unsupported("glDrawArrays", Opengl32Case::OutsideBuffer));
    }
    Ok(ctx.or_raise(read?))
}

/// # 契約
/// - 拒む: 読めない要素は access violation
/// - 後: いつも 0。使う配列の要素の値を渡す @test(sake::guests glarray::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlInt,)) -> Result<Reply, End>)]
fn gl_array_element(ctx: &mut Ctx<'_, '_, Opengl32>, (GlInt(element),): (GlInt,)) -> Result<Reply, End> {
    match elements(ctx, core::iter::once(element.cast_unsigned()))? {
        Ok(commands) => {
            for command in commands {
                submit(ctx, Order::Set(command))?;
            }
            Ok(Reply::Return(0))
        }
        Err(reply) => Ok(reply),
    }
}

/// glDrawArrays・glDrawElements の、つなぎ方の語と要素の数。
#[derive(Clone, Copy)]
struct Drawn {
    /// つなぎ方の語。
    primitive: u32,
    /// 要素の数。
    count: i32,
}

/// 配列の要素で描く引数を確かめる。
///
/// # 契約
/// - 拒む: glBegin と glEnd の間は GL_INVALID_OPERATION、次に知らないつなぎ方は GL_INVALID_ENUM、負の数は GL_INVALID_VALUE。リストを作っている間は、GL_INVALID_OPERATION だけは行うときに確かめる
/// - 後: 要素の数 @test(sake::guests glarray::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Context, Drawn) -> Result<u32, GlError>)]
fn drawn(context: &Context, Drawn { primitive, count }: Drawn) -> Result<u32, GlError> {
    if context.draft.is_none() {
        context.outside()?;
    }
    Primitive::new(primitive).ok_or(GlError::InvalidEnum)?;
    u32::try_from(count).map_err(|_| GlError::InvalidValue)
}

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`。読めない要素は access violation
/// - 後: いつも 0。`first` から続く要素の頂点の形を描く。数が 0 なら何も行わない。誤りは [`drawn`] @test(sake::guests glarray::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, Coord, Extent)) -> Result<Reply, End>)]
fn gl_draw_arrays(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(primitive), Coord(first), Extent(count)): (GlEnum, Coord, Extent)) -> Result<Reply, End> {
    let Some(count) = taken(ctx, |context| drawn(context, Drawn { primitive, count }))? else { return Ok(Reply::Return(0)) };
    if count == 0 {
        return Ok(Reply::Return(0));
    }
    match elements(ctx, (0..count).map(|element| Places::bytes(first.cast_unsigned()).at(element)))? {
        Ok(commands) => submit(ctx, Order::Batch(primitive, commands)),
        Err(reply) => Ok(reply),
    }
}

/// glDrawElements・glDrawRangeElementsWIN の引数。
#[derive(Clone, Copy)]
struct Listed {
    /// つなぎ方の語。
    primitive: u32,
    /// 要素の数。
    count: i32,
    /// 番号の型の語。
    kind: u32,
    /// 番号の並びの番地。
    from: Va,
    /// 使う番号の範囲 (glDrawRangeElementsWIN)。
    range: Option<IndexRange>,
}

/// 番号の並びのバイト。要素のバッファを束ねていれば、`from` はそのバッファの中の位置。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。読めない番地は access violation の答え。バッファの中身の外か、写しているバッファは [`Opengl32Case::OutsideBuffer`]
/// - 後: 並びのバイト @test(sake::guests glarray::the_default_host_matches_windows) @test(sake::guests gl2buffer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Va, Listing) -> Result<Result<Vec<u8>, Reply>, End>)]
fn indices(ctx: &mut Ctx<'_, '_, Opengl32>, from: Va, listing: Listing) -> Result<Result<Vec<u8>, Reply>, End> {
    let held = ask_both(ctx, |context, shared| {
        let name = context.arrays.bound.element;
        Ok((name != 0).then(|| shared.buffers.list(Source { buffer: name, at: from.get() }, listing)))
    });
    match held {
        Some(Some(list)) => list.map(Ok).ok_or_else(|| unsupported("glDrawElements", Opengl32Case::OutsideBuffer)),
        _ => read_list(ctx, from, listing.count, listing.size),
    }
}

/// # 契約
/// - 拒む: 描く先の画素を読み書きできなければ `End`。読めない番号と要素は access violation。範囲の外の番号は [`Opengl32Case::OutsideRange`]
/// - 後: いつも 0。並びの番号の要素の頂点の形を描く。数が 0 なら何も行わず、番号の型も確かめない。誤りは [`drawn`] の後に、逆向きの範囲の GL_INVALID_VALUE、知らない番号の型の GL_INVALID_ENUM @test(sake::guests glarray::the_default_host_matches_windows) @test(sake::guests wglext::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, Listed) -> Result<Reply, End>)]
fn draw_listed(ctx: &mut Ctx<'_, '_, Opengl32>, Listed { primitive, count, kind, from, range }: Listed) -> Result<Reply, End> {
    let done = Ok(Reply::Return(0));
    let checked = taken(ctx, |context| {
        let count = drawn(context, Drawn { primitive, count })?;
        if let Some(range) = range {
            range.ordered()?;
        }
        if count == 0 {
            return Ok(None);
        }
        Ok(Some((count, PickKind::new(kind).ok_or(GlError::InvalidEnum)?)))
    })?;
    let Some(Some((count, kind))) = checked else { return done };
    let picks = match indices(ctx, from, Listing { count, size: kind.size() })? {
        Ok(bytes) => kind.picks(&bytes),
        Err(reply) => return Ok(reply),
    };
    if range.is_some_and(|range| !range.holds(&picks)) {
        return Err(unsupported("glDrawRangeElementsWIN", Opengl32Case::OutsideRange));
    }
    match elements(ctx, picks.iter().copied())? {
        Ok(commands) => submit(ctx, Order::Batch(primitive, commands)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: [`draw_listed`] の拒むもの
/// - 後: [`draw_listed`] @test(sake::guests glarray::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, Extent, GlEnum, Va)) -> Result<Reply, End>)]
fn gl_draw_elements(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(primitive), Extent(count), GlEnum(kind), from): (GlEnum, Extent, GlEnum, Va)) -> Result<Reply, End> {
    draw_listed(ctx, Listed { primitive, count, kind, from, range: None })
}

/// # 契約
/// - 拒む: [`draw_listed`] の拒むもの
/// - 後: [`draw_listed`] @test(sake::guests wglext::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, GlInt, Extent, GlEnum, Va)) -> Result<Reply, End>)]
pub(super) fn gl_draw_range_elements(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(primitive), GlInt(start), GlInt(end), Extent(count), GlEnum(kind), from): (GlEnum, GlInt, GlInt, Extent, GlEnum, Va)) -> Result<Reply, End> {
    let range = Some(IndexRange { start: start.cast_unsigned(), end: end.cast_unsigned() });
    draw_listed(ctx, Listed { primitive, count, kind, from, range })
}
