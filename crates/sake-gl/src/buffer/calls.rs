//! バッファ オブジェクトの関数 (GL 1.5 と GL_ARB_vertex_buffer_object)。誤りは文脈に残し、結果は 0。今の文脈が無ければ何もしない。
//! 写すあいだは、中身の写しをプロセスのヒープに置く。

use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::portable::{PtrDiff, WordOut};
use sake_winapi::step::{Answer, Halt};

use super::{Buffer, Part, Target};
use crate::context::Context;
use crate::error::GlError;
use crate::memory::name_list;
use crate::view::View;

mod steps;
#[cfg(test)]
mod tests;

pub use steps::{BufferData, DeleteBuffers, Deleting, Filled, MapBuffer, Mapping, UnmapBuffer, Unmapped};

impl View<'_> {
    /// glBegin と glEnd の外で、所 `target` に束ねたバッファに `act` を行う。知らない所は GL_INVALID_ENUM、何も束ねていなければ
    /// GL_INVALID_OPERATION。誤りは文脈に残して `None`。
    fn bound<T>(&mut self, target: u32, act: impl FnOnce(&mut Buffer) -> Result<T, GlError>) -> Option<T> {
        self.act(|context: &mut Context, shared| {
            let name = context.arrays.bound.get(Target::new(target)?);
            act(shared.buffers.named(name)?)
        })
    }
}

/// `glBindBuffer(target, buffer)`。
///
/// # 契約
/// - 後: 名前を所に束ね、初めての名前は空のバッファになる。知らない所は GL_INVALID_ENUM @test(sake-gl buffer::calls::tests::calls_fill_and_read_back)
pub fn bind_buffer(mut state: View<'_>, (GlEnum(target), GlEnum(name)): (GlEnum, GlEnum)) -> Result<Answer, Halt> {
    state.act(|context, shared| {
        let target = Target::new(target)?;
        shared.buffers.create(name);
        context.arrays.bound.bind(target, name);
        Ok(())
    });
    Ok(Answer::new(0))
}

/// `glGenBuffers(n, buffers)`。
///
/// # 契約
/// - 後: 使っていない名前を書く。負の数は GL_INVALID_VALUE @test(sake-gl buffer::calls::tests::calls_fill_and_read_back)
pub fn gen_buffers(mut state: View<'_>, (GlInt(count), out): (GlInt, Va)) -> Result<Answer, Halt> {
    let made = state.act(|_, shared| shared.buffers.make(count));
    state.put(out, made.map(|made| name_list(&made)))
}

/// `glIsBuffer(buffer)`。
///
/// # 契約
/// - 後: バッファの名前なら 1。glBegin と glEnd の間と、文脈の無いときは 0 @test(sake-gl buffer::calls::tests::calls_fill_and_read_back)
pub fn is_buffer(mut state: View<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Answer, Halt> {
    let held = state.act(|_, shared| Ok(shared.buffers.holds(name)));
    Ok(Answer::new(u32::from(held.absent(Absent::Unset, false))))
}

/// `glBufferSubData(target, offset, size, data)`。
///
/// # 契約
/// - 後: 中身の一部に書く。はみ出しは GL_INVALID_VALUE、写していれば GL_INVALID_OPERATION @test(sake-gl buffer::calls::tests::calls_fill_and_read_back)
pub fn buffer_sub_data(mut state: View<'_>, (GlEnum(target), offset, size, from): (GlEnum, PtrDiff, PtrDiff, Va)) -> Result<Answer, Halt> {
    let Some(at) = state.bound(target, |buffer| buffer.span(Part { offset: offset.clamped(), size: size.clamped() })) else { return Ok(Answer::new(0)) };
    let mut data = vec![0; at.len()];
    state.guest.read_into(from, &mut data)?;
    state.bound(target, |buffer| {
        buffer.write(at, &data);
        Ok(())
    });
    Ok(Answer::new(0))
}

/// `glGetBufferSubData(target, offset, size, data)`。
///
/// # 契約
/// - 後: 中身の一部を書き出す。誤りは glBufferSubData と同じで、何も書かない @test(sake-gl buffer::calls::tests::calls_fill_and_read_back)
pub fn get_buffer_sub_data(mut state: View<'_>, (GlEnum(target), offset, size, out): (GlEnum, PtrDiff, PtrDiff, Va)) -> Result<Answer, Halt> {
    let part = state.bound(target, |buffer| buffer.span(Part { offset: offset.clamped(), size: size.clamped() }).map(|at| buffer.data().get(at).map(<[u8]>::to_vec)));
    state.put(out, part.flatten())
}

/// `glGetBufferParameteriv(target, name, value)`。
///
/// # 契約
/// - 後: 束ねたバッファの値を書く。知らない名前は GL_INVALID_ENUM、何も束ねていなければ GL_INVALID_OPERATION で、Windows はどちらも 0 を書く。知らない所と、glBegin と glEnd の間は何も書かない @test(sake-gl buffer::calls::tests::calls_fill_and_read_back)
pub fn get_buffer_parameter(mut state: View<'_>, (GlEnum(target), GlEnum(name), out): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    if state.act(|_, _| Target::new(target)).is_none() {
        return Ok(Answer::new(0));
    }
    let value = state.bound(target, |buffer| buffer.parameter(name)).absent(Absent::NotFound, 0);
    state.put(out, Some(value.to_le_bytes().to_vec()))
}

/// `glGetBufferPointerv(target, name, pointer)`。
///
/// # 契約
/// - 後: 写しの番地 (写していなければ NULL) を書く @test(sake-gl buffer::calls::tests::calls_map_and_release)
pub fn get_buffer_pointer(mut state: View<'_>, (GlEnum(target), GlEnum(name), out): (GlEnum, GlEnum, WordOut)) -> Result<Answer, Halt> {
    let at = state.bound(target, |buffer| buffer.pointer(name));
    state.put(out.at(), at.map(|at| out.encoded(at).to_vec()))
}
