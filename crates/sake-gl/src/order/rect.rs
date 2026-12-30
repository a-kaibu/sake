//! `glRect{f,d,i,s}v`。角は番地で渡す。

use core::marker::PhantomData;

use sake_mem::guest::Va;
use sake_winapi::step::Halt;

use super::Order;
use super::perform::Makes;
use crate::component::Stored;
use crate::memory::Places;
use crate::number::index;
use crate::view::View;

#[cfg(test)]
mod tests;

/// 型 `T` の二つの角で描く呼び出し。始めの角から読む。文脈が無ければ何も読まない。
#[derive(Debug)]
pub struct RectangleBehind<T>(PhantomData<T>);

impl<T: Stored> Makes for RectangleBehind<T> {
    type Args = (Va, Va);

    fn make(mut state: View<'_>, (from, to): (Va, Va)) -> Result<Option<Order>, Halt> {
        if state.current.is_none() {
            return Ok(None);
        }
        let mut corner = |at: Va| -> Result<[f32; 2], Halt> {
            let bytes = state.guest.read_vec(at, index(Places { start: at.get(), stride: T::SIZE }.length(2)))?;
            let mut corner = [0.0; 2];
            for (to, from) in corner.iter_mut().zip(T::list(&bytes)) {
                *to = from.number();
            }
            Ok(corner)
        };
        let from = corner(from)?;
        Ok(Some(Order::Rectangle([from, corner(to)?])))
    }
}
