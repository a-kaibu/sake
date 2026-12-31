//! ラスタの位置 (glRasterPos)、値で渡す glRect、glEnd の呼び出し。

use core::marker::PhantomData;

use sake_mem::guest::Va;
use sake_winapi::step::Halt;

use super::Order;
use super::perform::Makes;
use crate::component::{Component, Stored};
use crate::memory::Places;
use crate::number::index;
use crate::setters::current::Passed;
use crate::setters::vertex::placed;
use crate::view::View;

/// 番地 `at` の `N` 個の成分の位置にする呼び出し。文脈が無ければ何も読まない。
fn pointed<T: Stored, const N: u32>(mut state: View<'_>, at: Va) -> Result<Option<Order>, Halt> {
    if state.current.is_none() {
        return Ok(None);
    }
    let bytes = state.guest.read_vec(at, index(Places { start: at.get(), stride: T::SIZE }.length(N)))?;
    let mut parts = [0.0_f32; 4];
    for (to, from) in parts.iter_mut().zip(T::list(&bytes)) {
        *to = from.number();
    }
    let mut place = [0.0, 0.0, 0.0, 1.0];
    for (to, from) in place.iter_mut().zip(parts.into_iter().take(index(N))) {
        *to = from;
    }
    Ok(Some(Order::RasterAt(place)))
}

/// `glRasterPos2{d,f,i,s}(x, y)`。
#[derive(Debug)]
pub struct RasterPos2<T>(PhantomData<T>);

impl<T: Passed> Makes for RasterPos2<T> {
    type Args = (T::Word, T::Word);

    fn make(_state: View<'_>, (x, y): Self::Args) -> Result<Option<Order>, Halt> {
        Ok(Some(Order::RasterAt(placed([x, y].map(T::passed)))))
    }
}

/// `glRasterPos3{d,f,i,s}(x, y, z)`。
#[derive(Debug)]
pub struct RasterPos3<T>(PhantomData<T>);

impl<T: Passed> Makes for RasterPos3<T> {
    type Args = (T::Word, T::Word, T::Word);

    fn make(_state: View<'_>, (x, y, z): Self::Args) -> Result<Option<Order>, Halt> {
        Ok(Some(Order::RasterAt(placed([x, y, z].map(T::passed)))))
    }
}

/// `glRasterPos4{d,f,i,s}(x, y, z, w)`。
#[derive(Debug)]
pub struct RasterPos4<T>(PhantomData<T>);

impl<T: Passed> Makes for RasterPos4<T> {
    type Args = (T::Word, T::Word, T::Word, T::Word);

    fn make(_state: View<'_>, (x, y, z, w): Self::Args) -> Result<Option<Order>, Halt> {
        Ok(Some(Order::RasterAt(placed([x, y, z, w].map(T::passed)))))
    }
}

/// `glRasterPos{2,3,4}{d,f,i,s}v(v)` (`N` は成分の数)。
#[derive(Debug)]
pub struct RasterPosBehind<T, const N: u32>(PhantomData<T>);

impl<T: Stored, const N: u32> Makes for RasterPosBehind<T, N> {
    type Args = (Va,);

    fn make(state: View<'_>, (at,): (Va,)) -> Result<Option<Order>, Halt> {
        pointed::<T, N>(state, at)
    }
}

/// `glRect{d,f,i,s}(x1, y1, x2, y2)`。
#[derive(Debug)]
pub struct Rectangle<T>(PhantomData<T>);

impl<T: Passed> Makes for Rectangle<T> {
    type Args = (T::Word, T::Word, T::Word, T::Word);

    fn make(_state: View<'_>, (left, bottom, right, top): Self::Args) -> Result<Option<Order>, Halt> {
        let [left, bottom, right, top] = [left, bottom, right, top].map(T::passed).map(Component::number);
        Ok(Some(Order::Rectangle([[left, bottom], [right, top]])))
    }
}

/// `glEnd()`。
#[derive(Debug)]
pub struct End;

impl Makes for End {
    type Args = ();

    fn make(_state: View<'_>, (): ()) -> Result<Option<Order>, Halt> {
        Ok(Some(Order::End))
    }
}
