//! ヒープのブロックを取るか返すバッファの関数。

use sake_core::end::Broken;
use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::alloc::{Allocate, Release};
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::buffer::{Access, Filling};
use crate::error::GlError;
use crate::memory::Places;
use crate::number::index;
use crate::view::View;

/// glDeleteBuffers が一度に読む名前の数。
const BATCH: u32 = 1024;

/// 放せたことを確かめる。放せないのは、呼んだプログラムが写しを自分で返したとき。
const fn released(freed: bool) -> Result<(), Halt> {
    if freed { Ok(()) } else { Err(Halt::Broken(Broken::State("バッファの写し"))) }
}

/// `glDeleteBuffers(n, buffers)`。名前を消し、今の文脈の束ねと配列の指す先から外し、写していれば写しを返す。負の数は
/// GL_INVALID_VALUE。
#[derive(Debug)]
pub struct DeleteBuffers;

/// glDeleteBuffers の残り。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Deleting {
    /// 名前の並びの番地。
    names: Va,
    /// まだ読んでいない名前の範囲の始め。
    next: u32,
    /// 名前の数。
    count: u32,
    /// まだ返していない写し。
    blocks: Vec<u32>,
}

/// 返す写しがあれば頼み、無ければ次の名前を読んで消す。
fn delete_on(mut state: View<'_>, mut left: Deleting) -> Result<Step<Release, Deleting>, Halt> {
    loop {
        if let Some(block) = left.blocks.pop() {
            return Ok(Step::Ask(Release { block }, left));
        }
        let (start, count) = (left.next, left.count.saturating_sub(left.next).min(BATCH));
        if count == 0 {
            return Ok(Step::Done(Answer::new(0)));
        }
        let places = Places::words(left.names.get());
        let mut bytes = vec![0; index(places.length(count))];
        state.guest.read_into(Va::new(places.at(start)), &mut bytes)?;
        let names: Vec<u32> = bytes.as_chunks().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        let blocks = state.ask(|context, shared| {
            let mut blocks = Vec::new();
            for &name in names.iter().filter(|&&name| shared.buffers.holds(name)) {
                context.arrays.forget(name);
            }
            for &name in &names {
                blocks.extend(shared.buffers.delete(name));
            }
            Ok(blocks)
        });
        left.blocks = blocks.absent_default(Absent::Unset);
        left.next = start.saturating_add(count);
    }
}

impl Operation for DeleteBuffers {
    type Args = (GlInt, Va);
    type State<'a> = View<'a>;
    type Ask = Release;
    type Next = Deleting;

    fn start(mut state: View<'_>, (GlInt(count), names): (GlInt, Va)) -> Result<Step<Release, Deleting>, Halt> {
        let Some(count) = state.act(|_, _| u32::try_from(count).map_err(|_| GlError::InvalidValue)) else { return Ok(Step::Done(Answer::new(0))) };
        delete_on(state, Deleting { names, next: 0, count, blocks: Vec::new() })
    }

    fn resume(state: View<'_>, left: Deleting, freed: bool) -> Result<Step<Release, Deleting>, Halt> {
        released(freed)?;
        delete_on(state, left)
    }
}

/// `glBufferData(target, size, data, usage)`。束ねたバッファの中身を取り替え、写していれば解く。番地が NULL なら中身は 0。
#[derive(Debug)]
pub struct BufferData;

/// glBufferData が古い写しを返すのを待つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Filled;

impl Operation for BufferData {
    type Args = (GlEnum, GlInt, Va, GlEnum);
    type State<'a> = View<'a>;
    type Ask = Release;
    type Next = Filled;

    fn start(mut state: View<'_>, (GlEnum(target), GlInt(size), from, GlEnum(usage)): Self::Args) -> Result<Step<Release, Filled>, Halt> {
        let Some(size) = state.bound(target, |_| Filling { size, usage }.bytes()) else { return Ok(Step::Done(Answer::new(0))) };
        let mut data = vec![0; index(size)];
        if from != Va::new(0) {
            state.guest.read_into(from, &mut data)?;
        }
        Ok(match state.bound(target, |buffer| Ok(buffer.fill(data, usage))).flatten() {
            Some(block) => Step::Ask(Release { block }, Filled),
            None => Step::Done(Answer::new(0)),
        })
    }

    fn resume(_: View<'_>, _: Filled, freed: bool) -> Result<Step<Release, Filled>, Halt> {
        released(freed)?;
        Ok(Step::Done(Answer::new(0)))
    }
}

/// `glMapBuffer(target, access)`。中身の写しの番地。知らない写し方は GL_INVALID_ENUM、写していれば GL_INVALID_OPERATION、
/// 写しを置けなければ GL_OUT_OF_MEMORY で、どれも NULL。
#[derive(Debug)]
pub struct MapBuffer;

/// glMapBuffer が写しのブロックを待つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Mapping {
    /// 束ねた所の語。
    target: u32,
    /// 写し方の語。
    access: u32,
}

impl Operation for MapBuffer {
    type Args = (GlEnum, GlEnum);
    type State<'a> = View<'a>;
    type Ask = Allocate;
    type Next = Mapping;

    fn start(mut state: View<'_>, (GlEnum(target), GlEnum(access)): (GlEnum, GlEnum)) -> Result<Step<Allocate, Mapping>, Halt> {
        let Some(size) = state.bound(target, |buffer| buffer.mappable(access).map(|_| buffer.data().len())) else { return Ok(Step::Done(Answer::new(0))) };
        let size = u32::try_from(size).map_err(|_| Halt::Broken(Broken::State("バッファの大きさ")))?;
        Ok(Step::Ask(Allocate(vec![size]), Mapping { target, access }))
    }

    fn resume(mut state: View<'_>, Mapping { target, access }: Mapping, blocks: Option<Vec<u32>>) -> Result<Step<Allocate, Mapping>, Halt> {
        let Some(&block) = blocks.iter().flatten().next() else {
            state.ask(|_, _| Err::<(), _>(GlError::OutOfMemory));
            return Ok(Step::Done(Answer::new(0)));
        };
        let held: Option<(Access, Vec<u8>)> = state.bound(target, |buffer| Ok((buffer.mappable(access)?, buffer.data().to_vec())));
        let Some((access, data)) = held else { return Ok(Step::Done(Answer::new(0))) };
        state.guest.write(Va::new(block), &data)?;
        state.bound(target, |buffer| {
            buffer.map(access, block);
            Ok(())
        });
        Ok(Step::Done(Answer::new(block)))
    }
}

/// `glUnmapBuffer(target)`。写しの中身を取り込んで 1。写していなければ GL_INVALID_OPERATION で 0。
#[derive(Debug)]
pub struct UnmapBuffer;

/// glUnmapBuffer が写しを返すのを待つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Unmapped;

impl Operation for UnmapBuffer {
    type Args = (GlEnum,);
    type State<'a> = View<'a>;
    type Ask = Release;
    type Next = Unmapped;

    fn start(mut state: View<'_>, (GlEnum(target),): (GlEnum,)) -> Result<Step<Release, Unmapped>, Halt> {
        let Some((block, size)) = state.bound(target, |buffer| Ok((buffer.mapping()?, buffer.data().len()))) else { return Ok(Step::Done(Answer::new(0))) };
        let mut data = vec![0; size];
        state.guest.read_into(Va::new(block), &mut data)?;
        state.bound(target, |buffer| {
            buffer.unmap(&data);
            Ok(())
        });
        Ok(Step::Ask(Release { block }, Unmapped))
    }

    fn resume(_: View<'_>, _: Unmapped, freed: bool) -> Result<Step<Release, Unmapped>, Halt> {
        released(freed)?;
        Ok(Step::Done(Answer::new(1)))
    }
}
