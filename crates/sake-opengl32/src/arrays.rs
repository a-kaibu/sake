//! 頂点の配列の関数 (glVertexPointer・glDrawArrays など)。要素は、呼び出したときにゲストのメモリから読み、値を渡す呼び出しに直す。

use sake_gl::memory::Places;
use sake_gl::array::{Array, PickKind, PlaceName, Shape, Woven};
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
use sake::win::args::{Coord, Extent, GlBits, GlEnum, GlInt};
use sake::win::ctx::Ctx;

use super::Opengl32;
use super::cases::Opengl32Case;
use super::commands::Tell;
use super::lists::read_list;
use super::orders::{submit, taken};
use super::query::{ask, ask_both};

/// 頂点の配列の関数。
pub static APIS: [Api; 15] = [
    api!(Opengl32, "glArrayElement", gl_array_element),
    api!(Opengl32, "glColorPointer", Tell(|context: &mut Context, (GlInt(size), GlEnum(kind), GlInt(stride), at): (GlInt, GlEnum, GlInt, Va)| context.arrays.point(Array::Color, Shape { size, kind, stride }, at.get()))),
    api!(Opengl32, "glDisableClientState", Tell(|context: &mut Context, (GlEnum(array),): (GlEnum,)| enable(context, array, false))),
    api!(Opengl32, "glDrawArrays", gl_draw_arrays),
    api!(Opengl32, "glDrawElements", gl_draw_elements),
    api!(Opengl32, "glEdgeFlagPointer", Tell(|context: &mut Context, (GlInt(stride), at): (GlInt, Va)| context.arrays.point(Array::Edge, Shape { size: 1, kind: FLAG, stride }, at.get()))),
    api!(Opengl32, "glEnableClientState", Tell(|context: &mut Context, (GlEnum(array),): (GlEnum,)| enable(context, array, true))),
    api!(Opengl32, "glGetPointerv", gl_get_pointerv),
    api!(Opengl32, "glIndexPointer", Tell(|context: &mut Context, (GlEnum(kind), GlInt(stride), at): (GlEnum, GlInt, Va)| context.arrays.point(Array::Index, Shape { size: 1, kind, stride }, at.get()))),
    api!(Opengl32, "glInterleavedArrays", gl_interleaved_arrays),
    api!(Opengl32, "glNormalPointer", Tell(|context: &mut Context, (GlEnum(kind), GlInt(stride), at): (GlEnum, GlInt, Va)| context.arrays.point(Array::Normal, Shape { size: 3, kind, stride }, at.get()))),
    api!(Opengl32, "glPopClientAttrib", Tell(|context: &mut Context, (): ()| context.pop_client())),
    api!(Opengl32, "glPushClientAttrib", Tell(|context: &mut Context, (GlBits(mask),): (GlBits,)| context.push_client(mask))),
    api!(Opengl32, "glTexCoordPointer", Tell(|context: &mut Context, (GlInt(size), GlEnum(kind), GlInt(stride), at): (GlInt, GlEnum, GlInt, Va)| context.arrays.point(Array::Coord, Shape { size, kind, stride }, at.get()))),
    api!(Opengl32, "glVertexPointer", Tell(|context: &mut Context, (GlInt(size), GlEnum(kind), GlInt(stride), at): (GlInt, GlEnum, GlInt, Va)| context.arrays.point(Array::Vertex, Shape { size, kind, stride }, at.get()))),
];

/// 縁の配列の型 (GL_UNSIGNED_BYTE)。
const FLAG: u32 = 0x1401;
/// GL_FEEDBACK_BUFFER_POINTER。
const FEEDBACK_PLACE: u32 = 0xdf0;
/// GL_SELECTION_BUFFER_POINTER。
const SELECTION_PLACE: u32 = 0xdf3;

/// 語 `array` の配列を使うかを変える (glEnableClientState・glDisableClientState)。
///
/// # 契約
/// - 後: いつも成功。配列でない語は何も変えない @test(sake::guests glarray::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Context, u32, bool) -> Result<(), GlError>)]
const fn enable(context: &mut Context, array: u32, enabled: bool) -> Result<(), GlError> {
    if let Some(array) = Array::new(array) {
        context.arrays.enable(array, enabled);
    }
    Ok(())
}

/// # 契約
/// - 拒む: 形の表の後の語は [`Opengl32Case::WeavePastTable`]
/// - 後: いつも 0。まとめた並びを覚える。glBegin と glEnd の間は GL_INVALID_OPERATION、知らない形は GL_INVALID_ENUM、負の間は GL_INVALID_VALUE で何も覚えない @test(sake::guests glarray::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlInt, Va)) -> Result<Reply, End>)]
fn gl_interleaved_arrays(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(form), GlInt(stride), at): (GlEnum, GlInt, Va)) -> Result<Reply, End> {
    let woven = Woven { form, stride };
    let past = ask(ctx, |context| {
        context.outside()?;
        if woven.is_past_table() {
            return Ok(true);
        }
        context.arrays.weave(woven, at.get()).map(|()| false)
    });
    if past == Some(true) { Err(unsupported("glInterleavedArrays", Opengl32Case::WeavePastTable)) } else { Ok(Reply::Return(0)) }
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: いつも 0。配列の番地を書く。折り返しと選択の置き場は、渡していないので NULL。知らない名前は GL_INVALID_ENUM、glBegin と glEnd の間は GL_INVALID_OPERATION で何も書かない @test(sake::guests glarray::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, Va)) -> Result<Reply, End>)]
fn gl_get_pointerv(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(name), out): (GlEnum, Va)) -> Result<Reply, End> {
    let place = ask(ctx, |context| {
        context.outside()?;
        if matches!(name, FEEDBACK_PLACE | SELECTION_PLACE) {
            return Ok(0);
        }
        PlaceName::new(name).map(|name| context.arrays.place(name)).ok_or(GlError::InvalidEnum)
    });
    if let Some(place) = place && let Err(reply) = ctx.write_or_raise(out, &place.to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(0))
}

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
