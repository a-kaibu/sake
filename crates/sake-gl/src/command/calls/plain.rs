//! 名前の並びで形の決まらない、状態を変える関数 (glBlendFunc・glClipPlane・glMultiTexCoord*v)。

use sake_mem::guest::Va;
use sake_winapi::args::GlEnum;
use sake_winapi::step::{Answer, Halt};

use crate::command::Command;
use crate::component::{Component, Stored};
use crate::memory::Places;
use crate::number::index;
use crate::view::View;

/// `glBlendFunc(sfactor, dfactor)`。2.x の文脈では、色とアルファを分けた形にする。
///
/// # Errors
///
/// 無い。
pub fn blend_func(mut state: View<'_>, (GlEnum(source), GlEnum(dest)): (GlEnum, GlEnum)) -> Result<Answer, Halt> {
    let split = state.current.as_ref().is_some_and(|(context, _)| context.groups.exact);
    state.set(if split { Command::BlendFuncSeparate([source, dest, source, dest]) } else { Command::BlendFunc(source, dest) });
    Ok(Answer::new(0))
}

/// 番地 `at` の先の `N` 個の値。
fn read<T: Stored, const N: u32>(state: &mut View<'_>, at: Va) -> Result<Vec<T>, Halt> {
    let bytes = state.guest.read_vec(at, index(Places { start: at.get(), stride: T::SIZE }.length(N)))?;
    Ok(T::list(&bytes))
}

/// `glClipPlane(plane, equation)`。文脈が無ければ何も読まない。
///
/// # Errors
///
/// 読めない番地がある。
pub fn clip_plane(mut state: View<'_>, (GlEnum(plane), at): (GlEnum, Va)) -> Result<Answer, Halt> {
    if state.current.is_none() {
        return Ok(Answer::new(0));
    }
    let mut equation = [0.0; 4];
    for (to, from) in equation.iter_mut().zip(read::<f64, 4>(&mut state, at)?) {
        *to = from;
    }
    state.set(Command::ClipPlane(plane, equation));
    Ok(Answer::new(0))
}

/// `glMultiTexCoord{1,2,3,4}{f,d,i,s}v(target, v)`。文脈が無ければ何も読まない。
///
/// # Errors
///
/// 読めない番地がある。
pub fn multi_tex_coord<T: Stored, const N: u32>(mut state: View<'_>, (GlEnum(target), at): (GlEnum, Va)) -> Result<Answer, Halt> {
    if state.current.is_none() {
        return Ok(Answer::new(0));
    }
    let values: Vec<f32> = read::<T, N>(&mut state, at)?.into_iter().map(Component::number).collect();
    state.set(Command::multi_tex_coord(target, &values));
    Ok(Answer::new(0))
}
