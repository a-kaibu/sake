//! 汎用の頂点属性の値を番地で渡す関数 (`glVertexAttrib*v`)。ドライバーのある機械の OpenGL だけが持つ。

use sake_mem::guest::Va;
use sake_winapi::args::GlEnum;
use sake_winapi::step::{Answer, Halt};

use crate::command::Command;
use crate::component::{Component, Stored};
use crate::memory::Places;
use crate::number::index;
use crate::view::View;

/// 番地 `at` の先の `N` 個の値を `convert` で小数にして、番号 `number` の値にする。文脈が無ければ何も読まない。
fn put<T: Stored, const N: u32>(mut state: View<'_>, number: u32, at: Va, convert: fn(T) -> f32) -> Result<Answer, Halt> {
    if state.current.is_none() {
        return Ok(Answer::new(0));
    }
    let bytes = state.guest.read_vec(at, index(Places { start: at.get(), stride: T::SIZE }.length(N)))?;
    let values: Vec<f32> = T::list(&bytes).into_iter().map(convert).collect();
    state.set(Command::vertex_attribute(number, &values));
    Ok(Answer::new(0))
}

/// `glVertexAttrib{1,2,3,4}{f,d,s,b,i,ub,ui,us}v(index, v)`。足りない成分は (0, 0, 0, 1) のもの。
///
/// # Errors
///
/// 読めない番地がある。
pub fn vertex_attrib<T: Stored, const N: u32>(state: View<'_>, (GlEnum(number), at): (GlEnum, Va)) -> Result<Answer, Halt> {
    put::<T, N>(state, number, at, Component::number)
}

/// `glVertexAttrib4N{b,s,i,ub,us,ui}v(index, v)`。最も大きい整数が 1。
///
/// # Errors
///
/// 読めない番地がある。
pub fn vertex_attrib_scaled<T: Stored, const N: u32>(state: View<'_>, (GlEnum(number), at): (GlEnum, Va)) -> Result<Answer, Halt> {
    put::<T, N>(state, number, at, Component::attribute)
}
