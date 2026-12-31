//! 今のテクスチャの座標を置く関数 (glTexCoord)。渡さない成分は 0、最後の成分だけは 1。

use sake_mem::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::current::{Passed, behind};
use super::set;
use crate::command::Command;
use crate::component::{Component, Stored};
use crate::memory::Places;
use crate::number::index;
use crate::view::View;

/// 初めの成分が `given` の、今のテクスチャの座標にする呼び出し。
fn pointed<T: Component, const N: usize>(given: [T; N]) -> Command {
    let mut coords = [0.0, 0.0, 0.0, 1.0];
    for (to, from) in coords.iter_mut().zip(given) {
        *to = from.number();
    }
    Command::TexCoord(coords)
}

/// 番地 `at` の `N` 個の成分を、最後の成分から一つずつ確かめてから、まとめて読む。
fn backward<T: Stored + Default, const N: usize>(mut state: View<'_>, at: Va) -> Result<Answer, Halt> {
    if state.current.is_none() {
        return Ok(Answer::new(0));
    }
    let places = Places { start: at.get(), stride: T::SIZE };
    let mut numbers = [0_u32; N];
    for (number, to) in (0..).zip(numbers.iter_mut()) {
        *to = number;
    }
    for number in numbers.into_iter().rev() {
        let mut bytes = vec![0; index(T::SIZE)];
        state.guest.read_into(Va::new(places.at(number)), &mut bytes)?;
    }
    behind::<T, N>(state, at, pointed)
}

/// `glTexCoord1{d,f,i,s}(s)`。
///
/// # Errors
///
/// 無い。
pub fn tex_coord1<T: Passed>(state: View<'_>, (s,): (T::Word,)) -> Result<Answer, Halt> {
    set(state, pointed([T::passed(s)]))
}

/// `glTexCoord2{d,f,i,s}(s, t)`。
///
/// # Errors
///
/// 無い。
pub fn tex_coord2<T: Passed>(state: View<'_>, (s, t): (T::Word, T::Word)) -> Result<Answer, Halt> {
    set(state, pointed([s, t].map(T::passed)))
}

/// `glTexCoord3{d,f,i,s}(s, t, r)`。
///
/// # Errors
///
/// 無い。
pub fn tex_coord3<T: Passed>(state: View<'_>, (s, t, r): (T::Word, T::Word, T::Word)) -> Result<Answer, Halt> {
    set(state, pointed([s, t, r].map(T::passed)))
}

/// `glTexCoord4{d,f,i,s}(s, t, r, q)`。
///
/// # Errors
///
/// 無い。
pub fn tex_coord4<T: Passed>(state: View<'_>, (s, t, r, q): (T::Word, T::Word, T::Word, T::Word)) -> Result<Answer, Halt> {
    set(state, pointed([s, t, r, q].map(T::passed)))
}

/// `glTexCoord1{..}v(v)`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn tex_coord1_at<T: Stored + Default>(state: View<'_>, (at,): (Va,)) -> Result<Answer, Halt> {
    behind::<T, 1>(state, at, pointed)
}

/// `glTexCoord2{..}v(v)`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn tex_coord2_at<T: Stored + Default>(state: View<'_>, (at,): (Va,)) -> Result<Answer, Halt> {
    backward::<T, 2>(state, at)
}

/// `glTexCoord3{..}v(v)`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn tex_coord3_at<T: Stored + Default>(state: View<'_>, (at,): (Va,)) -> Result<Answer, Halt> {
    backward::<T, 3>(state, at)
}

/// `glTexCoord4{..}v(v)`。
///
/// # Errors
///
/// 読めない番地がある。
pub fn tex_coord4_at<T: Stored + Default>(state: View<'_>, (at,): (Va,)) -> Result<Answer, Halt> {
    backward::<T, 4>(state, at)
}
