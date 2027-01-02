//! 頂点の配列の要素で描く関数 (glArrayElement・glDrawArrays・glDrawElements)。要素は、呼び出したときにゲストのメモリか
//! バッファから読み、値を渡す呼び出しに直す。

use sake_mem::guest::Va;
use sake_winapi::args::{Extent, GlEnum, GlInt};
use sake_winapi::portable::ArrayIndex;
use sake_winapi::step::{Answer, Halt};

use super::PickKind;
use crate::buffer::{Listing, Source};
use crate::cases::GlCase;
use crate::command::Command;
use crate::context::Context;
use crate::error::GlError;
use crate::memory::{Batch, Batches, Places};
use crate::names::Primitive;
use crate::order::Order;
use crate::order::perform::Makes;
use crate::range::IndexRange;
use crate::view::View;

#[cfg(test)]
mod tests;

/// 一度に読む番号の数。
const BATCH: u32 = 4096;

impl View<'_> {
    /// 使う配列の要素 `picks` を順に読んだ、値を渡す呼び出し。並びがバッファにあれば、そのバッファから読む。今の文脈が無ければ空。
    fn elements(&mut self, picks: impl Iterator<Item = u32>) -> Result<Vec<Command>, Halt> {
        let mut made = Vec::new();
        let Some((context, shared)) = self.current.as_mut() else { return Ok(made) };
        let arrays = context.arrays;
        let guest = &mut self.guest;
        let mut outside = false;
        for pick in picks {
            let mut source = |Source { buffer, at }: Source, out: &mut [u8]| {
                if buffer == 0 {
                    return guest.read_into(Va::new(at), out);
                }
                outside |= !shared.buffers.read(Source { buffer, at }, out);
                Ok(())
            };
            let read = arrays.element(pick, &mut source, &mut made);
            if outside {
                return Err(Halt::Refused(GlCase::OutsideBuffer.into()));
            }
            read?;
        }
        Ok(made)
    }

    /// 番号の並びのバイト。要素のバッファを束ねていれば、`from` はそのバッファの中の位置。
    fn indices(&mut self, from: Va, listing: Listing) -> Result<Vec<u8>, Halt> {
        let held = self.current.as_ref().and_then(|(context, shared)| {
            let name = context.arrays.bound.element;
            (name != 0).then(|| shared.buffers.list(Source { buffer: name, at: from.get() }, listing))
        });
        match held {
            Some(list) => list.ok_or(Halt::Refused(GlCase::OutsideBuffer.into())),
            None => self.listed(from, listing),
        }
    }

    /// 番地 `from` の、`size` バイトずつの `count` 個の並び。大きな数でも、読める所までしか場所を取らない。
    pub(crate) fn listed(&mut self, from: Va, Listing { count, size }: Listing) -> Result<Vec<u8>, Halt> {
        let places = Places { start: from.get(), stride: size };
        let mut list = Vec::new();
        for Batch { start, count } in (Batches { count, size: BATCH }).split() {
            list.extend(self.guest.read_vec(Va::new(places.at(start)), crate::number::index(places.length(count)))?);
        }
        Ok(list)
    }
}

/// 番地の計算に使う要素の番号。x64 の呼び出しの負の番号は拒む。
fn offset(element: ArrayIndex) -> Result<u32, Halt> {
    match element.offset() {
        Some(offset) => Ok(offset),
        None => Err(Halt::Refused(GlCase::WideNegativeElement.into())),
    }
}

/// `glArrayElement(i)`。
///
/// # Errors
///
/// 読めない要素か、バッファの中身の外。
pub fn array_element(mut state: View<'_>, (element,): (ArrayIndex,)) -> Result<Answer, Halt> {
    let element = offset(element)?;
    for command in state.elements(core::iter::once(element))? {
        state.set(command);
    }
    Ok(Answer::new(0))
}

/// glDrawArrays・glDrawElements の、つなぎ方の語と要素の数。
#[derive(Clone, Copy)]
struct Drawn {
    primitive: u32,
    count: i32,
}

/// 配列の要素で描く引数を確かめる。glBegin と glEnd の間は GL_INVALID_OPERATION、次に知らないつなぎ方は GL_INVALID_ENUM、
/// 負の数は GL_INVALID_VALUE。リストを作っている間は、GL_INVALID_OPERATION だけは行うときに確かめる。
fn drawn(context: &Context, Drawn { primitive, count }: Drawn) -> Result<u32, GlError> {
    if context.draft.is_none() {
        context.outside()?;
    }
    Primitive::new(primitive).ok_or(GlError::InvalidEnum)?;
    u32::try_from(count).map_err(|_| GlError::InvalidValue)
}

/// `glDrawArrays(mode, first, count)`。数が 0 なら何も行わない。
#[derive(Debug)]
pub struct DrawArrays;

impl Makes for DrawArrays {
    type Args = (GlEnum, ArrayIndex, Extent);

    fn make(mut state: View<'_>, (GlEnum(primitive), first, Extent(count)): Self::Args) -> Result<Option<Order>, Halt> {
        let Some(count) = state.taken(|context| drawn(context, Drawn { primitive, count })).filter(|&count| count != 0) else { return Ok(None) };
        let picks = Places::bytes(offset(first)?);
        let commands = state.elements((0..count).map(|element| picks.at(element)))?;
        Ok(Some(Order::Batch(primitive, commands)))
    }
}

/// glDrawElements・glDrawRangeElementsWIN の引数。
struct Listed {
    primitive: u32,
    count: i32,
    kind: u32,
    from: Va,
    range: Option<IndexRange>,
}

/// 番号の並びで描く呼び出し。数が 0 なら何も行わず、番号の型も確かめない。誤りは [`drawn`] の後に、逆向きの範囲の
/// GL_INVALID_VALUE、知らない番号の型の GL_INVALID_ENUM。
fn listed(mut state: View<'_>, Listed { primitive, count, kind, from, range }: Listed) -> Result<Option<Order>, Halt> {
    let Some(count) = state.taken(|context| {
        let count = drawn(context, Drawn { primitive, count })?;
        match range {
            Some(range) => range.ordered().map(|_| count),
            None => Ok(count),
        }
    }) else {
        return Ok(None);
    };
    if count == 0 {
        return Ok(None);
    }
    let Some(kind) = state.taken(|_| PickKind::new(kind).ok_or(GlError::InvalidEnum)) else { return Ok(None) };
    let bytes = state.indices(from, Listing { count, size: kind.size() })?;
    let picks = kind.picks(&bytes);
    if range.is_some_and(|range| !range.holds(&picks)) {
        return Err(Halt::Refused(GlCase::OutsideRange.into()));
    }
    let commands = state.elements(picks.into_iter())?;
    Ok(Some(Order::Batch(primitive, commands)))
}

/// `glDrawElements(mode, count, type, indices)`。
#[derive(Debug)]
pub struct DrawElements;

impl Makes for DrawElements {
    type Args = (GlEnum, Extent, GlEnum, Va);

    fn make(state: View<'_>, (GlEnum(primitive), Extent(count), GlEnum(kind), from): Self::Args) -> Result<Option<Order>, Halt> {
        listed(state, Listed { primitive, count, kind, from, range: None })
    }
}

/// `glDrawRangeElementsWIN(mode, start, end, count, type, indices)`。
#[derive(Debug)]
pub struct DrawRangeElements;

impl Makes for DrawRangeElements {
    type Args = (GlEnum, GlInt, GlInt, Extent, GlEnum, Va);

    fn make(state: View<'_>, (GlEnum(primitive), GlInt(start), GlInt(end), Extent(count), GlEnum(kind), from): Self::Args) -> Result<Option<Order>, Halt> {
        let range = Some(IndexRange { start: start.cast_unsigned(), end: end.cast_unsigned() });
        listed(state, Listed { primitive, count, kind, from, range })
    }
}
