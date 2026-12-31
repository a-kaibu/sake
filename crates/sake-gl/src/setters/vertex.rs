//! 頂点を置く関数 (glVertex)。渡さない z は 0、w は 1。

use sake_mem::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::current::{Passed, behind};
use super::set;
use crate::command::Command;
use crate::component::{Component, Stored};
use crate::view::View;

/// 初めの成分が `given` の位置。
pub(crate) fn placed<T: Component, const N: usize>(given: [T; N]) -> [f32; 4] {
    let mut place = [0.0, 0.0, 0.0, 1.0];
    for (to, from) in place.iter_mut().zip(given) {
        *to = from.number();
    }
    place
}

/// 頂点の呼び出し。
fn vertex<T: Component, const N: usize>(given: [T; N]) -> Command {
    Command::Vertex(placed(given))
}

/// `glVertex2{d,f,i,s}(x, y)`。
///
/// # Errors
///
/// 無い。
pub fn vertex2<T: Passed>(state: View<'_>, (x, y): (T::Word, T::Word)) -> Result<Answer, Halt> {
    set(state, vertex([x, y].map(T::passed)))
}

/// `glVertex3{d,f,i,s}(x, y, z)`。
///
/// # Errors
///
/// 無い。
pub fn vertex3<T: Passed>(state: View<'_>, (x, y, z): (T::Word, T::Word, T::Word)) -> Result<Answer, Halt> {
    set(state, vertex([x, y, z].map(T::passed)))
}

/// `glVertex4{d,f,i,s}(x, y, z, w)`。
///
/// # Errors
///
/// 無い。
pub fn vertex4<T: Passed>(state: View<'_>, (x, y, z, w): (T::Word, T::Word, T::Word, T::Word)) -> Result<Answer, Halt> {
    set(state, vertex([x, y, z, w].map(T::passed)))
}

/// `glVertex2{..}v(v)`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn vertex2_at<T: Stored + Default>(state: View<'_>, (at,): (Va,)) -> Result<Answer, Halt> {
    behind::<T, 2>(state, at, vertex)
}

/// `glVertex3{..}v(v)`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn vertex3_at<T: Stored + Default>(state: View<'_>, (at,): (Va,)) -> Result<Answer, Halt> {
    behind::<T, 3>(state, at, vertex)
}

/// `glVertex4{..}v(v)`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn vertex4_at<T: Stored + Default>(state: View<'_>, (at,): (Va,)) -> Result<Answer, Halt> {
    behind::<T, 4>(state, at, vertex)
}
