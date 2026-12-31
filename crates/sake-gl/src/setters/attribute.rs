//! 複数のテクスチャの座標 (glMultiTexCoord) と汎用の頂点属性 (glVertexAttrib) の値を置く関数。

use sake_winapi::args::GlEnum;
use sake_winapi::step::{Answer, Halt};

use super::current::Passed;
use super::set;
use crate::command::Command;
use crate::component::Component;
use crate::view::View;

/// 単位の語 `target` の座標を `values` にする呼び出し。
fn unit_coords<T: Component, const N: usize>(target: u32, values: [T; N]) -> Command {
    Command::multi_tex_coord(target, &values.map(Component::number))
}

/// 番号 `index` の値を `values` にする呼び出し。
fn attribute<T: Component, const N: usize>(index: u32, values: [T; N]) -> Command {
    Command::vertex_attribute(index, &values.map(Component::number))
}

/// `glMultiTexCoord1{d,f,i,s}(target, s)`。
///
/// # Errors
///
/// 無い。
pub fn multi_tex_coord1<T: Passed>(state: View<'_>, (GlEnum(target), s): (GlEnum, T::Word)) -> Result<Answer, Halt> {
    set(state, unit_coords(target, [T::passed(s)]))
}

/// `glMultiTexCoord2{d,f,i,s}(target, s, t)`。
///
/// # Errors
///
/// 無い。
pub fn multi_tex_coord2<T: Passed>(state: View<'_>, (GlEnum(target), s, t): (GlEnum, T::Word, T::Word)) -> Result<Answer, Halt> {
    set(state, unit_coords(target, [s, t].map(T::passed)))
}

/// `glMultiTexCoord3{d,f,i,s}(target, s, t, r)`。
///
/// # Errors
///
/// 無い。
pub fn multi_tex_coord3<T: Passed>(state: View<'_>, (GlEnum(target), s, t, r): (GlEnum, T::Word, T::Word, T::Word)) -> Result<Answer, Halt> {
    set(state, unit_coords(target, [s, t, r].map(T::passed)))
}

/// `glMultiTexCoord4{d,f,i,s}(target, s, t, r, q)`。
///
/// # Errors
///
/// 無い。
pub fn multi_tex_coord4<T: Passed>(state: View<'_>, (GlEnum(target), s, t, r, q): (GlEnum, T::Word, T::Word, T::Word, T::Word)) -> Result<Answer, Halt> {
    set(state, unit_coords(target, [s, t, r, q].map(T::passed)))
}

/// `glVertexAttrib1{d,f,s}(index, x)`。
///
/// # Errors
///
/// 無い。
pub fn vertex_attrib1<T: Passed>(state: View<'_>, (GlEnum(index), x): (GlEnum, T::Word)) -> Result<Answer, Halt> {
    set(state, attribute(index, [T::passed(x)]))
}

/// `glVertexAttrib2{d,f,s}(index, x, y)`。
///
/// # Errors
///
/// 無い。
pub fn vertex_attrib2<T: Passed>(state: View<'_>, (GlEnum(index), x, y): (GlEnum, T::Word, T::Word)) -> Result<Answer, Halt> {
    set(state, attribute(index, [x, y].map(T::passed)))
}

/// `glVertexAttrib3{d,f,s}(index, x, y, z)`。
///
/// # Errors
///
/// 無い。
pub fn vertex_attrib3<T: Passed>(state: View<'_>, (GlEnum(index), x, y, z): (GlEnum, T::Word, T::Word, T::Word)) -> Result<Answer, Halt> {
    set(state, attribute(index, [x, y, z].map(T::passed)))
}

/// `glVertexAttrib4{d,f,s}(index, x, y, z, w)`。
///
/// # Errors
///
/// 無い。
pub fn vertex_attrib4<T: Passed>(state: View<'_>, (GlEnum(index), x, y, z, w): (GlEnum, T::Word, T::Word, T::Word, T::Word)) -> Result<Answer, Halt> {
    set(state, attribute(index, [x, y, z, w].map(T::passed)))
}

/// `glVertexAttrib4Nub(index, x, y, z, w)` (最も大きい整数が 1)。
///
/// # Errors
///
/// 無い。
pub fn vertex_attrib4_scaled<T: Passed>(state: View<'_>, (GlEnum(index), x, y, z, w): (GlEnum, T::Word, T::Word, T::Word, T::Word)) -> Result<Answer, Halt> {
    let values = [x, y, z, w].map(T::passed).map(Component::color);
    set(state, Command::vertex_attribute(index, &values))
}
