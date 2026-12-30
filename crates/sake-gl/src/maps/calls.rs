//! 画素の値の表の関数 (glPixelMap・glGetPixelMap)。型の違う形は、表の値の型 ([`Entry`]) だけが違う。

use sake_mem::guest::Va;
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::step::{Answer, Halt};

use super::{Entry, MapName};
use crate::error::GlError;
use crate::memory::Places;
use crate::number::index;
use crate::view::View;

#[cfg(test)]
mod tests;

/// `glPixelMap{fv,uiv,usv}(map, mapsize, values)`。名前と数の誤りは [`MapName::sized`]。
///
/// # Errors
///
/// 読めない番地がある。番地は後ろの値から調べる。
pub fn pixel_map<T: Entry>(mut state: View<'_>, (GlEnum(name), GlInt(count), from): (GlEnum, GlInt, Va)) -> Result<Answer, Halt> {
    let (name, count) = match MapName::sized(name, count) {
        Ok(sized) => sized,
        // 負の数は値を読む前に分かり、他の誤りは行うときに確かめる。
        Err(error) => {
            if count < 0 {
                state.raise(error);
            } else {
                state.refuse(error);
            }
            return Ok(Answer::new(0));
        }
    };
    if state.current.is_none() {
        return Ok(Answer::new(0));
    }
    let places = Places { start: from.get(), stride: T::SIZE };
    match state.guest.read_vec(from, index(places.length(count))) {
        Ok(bytes) => state.fill(name, T::table(&bytes)),
        Err(mut halt) => {
            // Windows は後ろの値から読む。
            for place in (0..count).rev() {
                if let Err(first) = state.guest.read_vec(Va::new(places.at(place)), index(T::SIZE)) {
                    halt = first;
                    break;
                }
            }
            return Err(halt);
        }
    }
    Ok(Answer::new(0))
}

/// `glGetPixelMap{fv,uiv,usv}(map, values)`。知らない名前は GL_INVALID_ENUM。
///
/// # Errors
///
/// 書けない番地がある。その前の値までは書いてある。
pub fn get_pixel_map<T: Entry>(mut state: View<'_>, (GlEnum(name), to): (GlEnum, Va)) -> Result<Answer, Halt> {
    let Some(values) = state.act(|context, _| MapName::new(name).map(|name| context.maps.get::<T>(name)).ok_or(GlError::InvalidEnum)) else { return Ok(Answer::new(0)) };
    let mut bytes = Vec::new();
    for value in values {
        value.put(&mut bytes);
    }
    state.put_whole(to, &bytes, T::SIZE)?;
    Ok(Answer::new(0))
}
