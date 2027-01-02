//! 頂点の配列の並びを覚える関数と読む関数。覚えるのは表示リストを作っている間もすぐに行う。glBegin と glEnd の間は
//! GL_INVALID_OPERATION で何も覚えない。今の文脈が無ければ何もしない。

use sake_mem::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::args::{GlBits, GlEnum, GlInt};
use sake_winapi::step::{Answer, Halt};

use super::{Array, PlaceName, Pointing, Shape, Woven};
use crate::cases::GlCase;
use crate::context::Context;
use crate::error::GlError;
use crate::view::View;
use sake_num::{Absent, OrAbsent};

#[cfg(test)]
mod tests;

/// 縁の配列の型 (GL_UNSIGNED_BYTE)。
const FLAG: u32 = 0x1401;
/// GL_FEEDBACK_BUFFER_POINTER。
const FEEDBACK_PLACE: u32 = 0xdf0;
/// GL_SELECTION_BUFFER_POINTER。
const SELECTION_PLACE: u32 = 0xdf3;

impl View<'_> {
    /// glBegin と glEnd の外で、文脈に値を覚えさせる。
    fn tell(&mut self, told: impl FnOnce(&mut Context) -> Result<(), GlError>) -> Result<Answer, Halt> {
        self.act(|context, _| told(context));
        Ok(Answer::new(0))
    }

    /// 配列 `array` の並びを覚える。
    fn point(&mut self, array: Array, shape: Shape, at: Va) -> Result<Answer, Halt> {
        self.tell(|context| context.arrays.point(array, shape, at.get()))
    }

    /// 語 `word` の配列を使うかを変える。配列でない語は何も変えない。
    fn enable_array(&mut self, word: u32, enabled: bool) -> Result<Answer, Halt> {
        self.tell(|context| {
            if let Some(array) = Array::new(word) {
                context.arrays.enable(array, enabled);
            }
            Ok(())
        })
    }
}

/// `glVertexPointer(size, type, stride, pointer)`。
///
/// # 契約
/// - 後: [`crate::array::Arrays::point`] @test(sake-gl array::calls::tests::pointers_are_kept_and_answered)
pub fn vertex_pointer(mut state: View<'_>, (GlInt(size), GlEnum(kind), GlInt(stride), at): (GlInt, GlEnum, GlInt, Va)) -> Result<Answer, Halt> {
    state.point(Array::Vertex, Shape { size, kind, stride }, at)
}

/// `glColorPointer(size, type, stride, pointer)`。
///
/// # 契約
/// - 後: [`crate::array::Arrays::point`] @test(sake-gl array::calls::tests::pointers_are_kept_and_answered)
pub fn color_pointer(mut state: View<'_>, (GlInt(size), GlEnum(kind), GlInt(stride), at): (GlInt, GlEnum, GlInt, Va)) -> Result<Answer, Halt> {
    state.point(Array::Color, Shape { size, kind, stride }, at)
}

/// `glTexCoordPointer(size, type, stride, pointer)`。
///
/// # 契約
/// - 後: [`crate::array::Arrays::point`] @test(sake-gl array::calls::tests::pointers_are_kept_and_answered)
pub fn tex_coord_pointer(mut state: View<'_>, (GlInt(size), GlEnum(kind), GlInt(stride), at): (GlInt, GlEnum, GlInt, Va)) -> Result<Answer, Halt> {
    state.point(Array::Coord, Shape { size, kind, stride }, at)
}

/// `glNormalPointer(type, stride, pointer)`。
///
/// # 契約
/// - 後: 3 成分の [`crate::array::Arrays::point`] @test(sake-gl array::calls::tests::pointers_are_kept_and_answered)
pub fn normal_pointer(mut state: View<'_>, (GlEnum(kind), GlInt(stride), at): (GlEnum, GlInt, Va)) -> Result<Answer, Halt> {
    state.point(Array::Normal, Shape { size: 3, kind, stride }, at)
}

/// `glIndexPointer(type, stride, pointer)`。
///
/// # 契約
/// - 後: 1 成分の [`crate::array::Arrays::point`] @test(sake-gl array::calls::tests::pointers_are_kept_and_answered)
pub fn index_pointer(mut state: View<'_>, (GlEnum(kind), GlInt(stride), at): (GlEnum, GlInt, Va)) -> Result<Answer, Halt> {
    state.point(Array::Index, Shape { size: 1, kind, stride }, at)
}

/// `glEdgeFlagPointer(stride, pointer)`。
///
/// # 契約
/// - 後: GL_UNSIGNED_BYTE の [`crate::array::Arrays::point`] @test(sake-gl array::calls::tests::pointers_are_kept_and_answered)
pub fn edge_flag_pointer(mut state: View<'_>, (GlInt(stride), at): (GlInt, Va)) -> Result<Answer, Halt> {
    state.point(Array::Edge, Shape { size: 1, kind: FLAG, stride }, at)
}

/// `glEnableClientState(array)`。
///
/// # 契約
/// - 後: 配列を使う。配列でない語は何も変えない @test(sake-gl array::calls::tests::pointers_are_kept_and_answered)
pub fn enable_client_state(mut state: View<'_>, (GlEnum(array),): (GlEnum,)) -> Result<Answer, Halt> {
    state.enable_array(array, true)
}

/// `glDisableClientState(array)`。
///
/// # 契約
/// - 後: 配列を使わない。配列でない語は何も変えない @test(sake-gl array::calls::tests::pointers_are_kept_and_answered)
pub fn disable_client_state(mut state: View<'_>, (GlEnum(array),): (GlEnum,)) -> Result<Answer, Halt> {
    state.enable_array(array, false)
}

/// `glClientActiveTexture(texture)`。
///
/// # 契約
/// - 後: 座標の配列の呼び出しがその単位を向く。単位の外の語は GL_INVALID_ENUM @test(sake-gl array::calls::tests::pointers_are_kept_and_answered)
pub fn client_active_texture(mut state: View<'_>, (GlEnum(unit),): (GlEnum,)) -> Result<Answer, Halt> {
    state.tell(|context| context.arrays.point_unit(unit))
}

/// `glPushClientAttrib(mask)`。
///
/// # 契約
/// - 後: [`Context::push_client`] @test(sake-gl array::calls::tests::pointers_are_kept_and_answered)
pub fn push_client_attrib(mut state: View<'_>, (GlBits(mask),): (GlBits,)) -> Result<Answer, Halt> {
    state.tell(|context| context.push_client(mask))
}

/// `glPopClientAttrib()`。
///
/// # 契約
/// - 後: [`Context::pop_client`] @test(sake-gl array::calls::tests::pointers_are_kept_and_answered)
pub fn pop_client_attrib(mut state: View<'_>, (): ()) -> Result<Answer, Halt> {
    state.tell(Context::pop_client)
}

/// `glInterleavedArrays(format, stride, pointer)`。
///
/// # 契約
/// - 拒む: 形の表の後の語は扱わない
/// - 後: まとめた並びを覚える。知らない形は GL_INVALID_ENUM、負の間は GL_INVALID_VALUE で何も覚えない @test(sake-gl array::calls::tests::pointers_are_kept_and_answered)
pub fn interleaved_arrays(mut state: View<'_>, (GlEnum(form), GlInt(stride), at): (GlEnum, GlInt, Va)) -> Result<Answer, Halt> {
    let woven = Woven { form, stride };
    let past = state.act(|context, _| {
        if woven.is_past_table() {
            return Ok(true);
        }
        context.arrays.weave(woven, at.get()).map(|()| false)
    });
    if past == Some(true) { Err(Halt::Refused(GlCase::WeavePastTable.into())) } else { Ok(Answer::new(0)) }
}

/// `glGetPointerv(name, pointer)`。
///
/// # 契約
/// - 後: 配列の番地を書く。選択の置き場は glSelectBuffer の番地。折り返しの置き場は glFeedbackBuffer の番地で、渡していなければ NULL。知らない名前は GL_INVALID_ENUM で何も書かない @test(sake-gl array::calls::tests::pointers_are_kept_and_answered)
pub fn get_pointerv(mut state: View<'_>, (GlEnum(name), out): (GlEnum, WordOut)) -> Result<Answer, Halt> {
    let place = state.act(|context, _| {
        if name == FEEDBACK_PLACE {
            return Ok(context.selection.returned().map(|returned| returned.buffer.at).absent(Absent::Unset, 0));
        }
        if name == SELECTION_PLACE {
            return Ok(context.selection.buffer().at);
        }
        PlaceName::new(name).map(|name| context.arrays.place(name)).ok_or(GlError::InvalidEnum)
    });
    state.put(out.at(), place.map(|place| out.encoded(place).to_vec()))
}

/// `glVertexAttribPointer(index, size, type, normalized, stride, pointer)`。
///
/// # 契約
/// - 後: [`crate::array::Arrays::point_attribute`] @test(sake-gl array::calls::tests::attribute_arrays_are_kept)
pub fn vertex_attrib_pointer(mut state: View<'_>, (index, GlInt(size), GlEnum(kind), normalized, GlInt(stride), at): (GlEnum, GlInt, GlEnum, GlEnum, GlInt, Va)) -> Result<Answer, Halt> {
    let pointing = Pointing { index: index.0, shape: Shape { size, kind, stride }, normalized: normalized.0.to_le_bytes()[0] != 0 };
    state.tell(|context| context.arrays.point_attribute(pointing, at.get()))
}

/// `glEnableVertexAttribArray(index)`。
///
/// # 契約
/// - 後: [`crate::array::Arrays::enable_attribute`] @test(sake-gl array::calls::tests::attribute_arrays_are_kept)
pub fn enable_vertex_attrib_array(mut state: View<'_>, (GlEnum(index),): (GlEnum,)) -> Result<Answer, Halt> {
    state.tell(|context| context.arrays.enable_attribute(index, true))
}

/// `glDisableVertexAttribArray(index)`。
///
/// # 契約
/// - 後: [`crate::array::Arrays::enable_attribute`] @test(sake-gl array::calls::tests::attribute_arrays_are_kept)
pub fn disable_vertex_attrib_array(mut state: View<'_>, (GlEnum(index),): (GlEnum,)) -> Result<Answer, Halt> {
    state.tell(|context| context.arrays.enable_attribute(index, false))
}
