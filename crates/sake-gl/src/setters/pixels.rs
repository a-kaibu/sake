//! 画像の画素の置き方と変え方を置く関数。

use sake_winapi::args::{GlEnum, GlInt, SingleBits};
use sake_winapi::step::{Answer, Halt};

use super::{set, single};
use crate::command::Command;
use crate::component::Component;
use crate::pixel::Amount;
use crate::view::View;

/// `glPixelStoref(pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn pixel_store_single(state: View<'_>, (GlEnum(name), value): (GlEnum, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::PixelStore(name, Amount::single(single(value))))
}

/// `glPixelStorei(pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn pixel_store_integer(state: View<'_>, (GlEnum(name), GlInt(value)): (GlEnum, GlInt)) -> Result<Answer, Halt> {
    set(state, Command::PixelStore(name, Amount::integer(value)))
}

/// `glPixelTransferf(pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn pixel_transfer_single(state: View<'_>, (GlEnum(name), value): (GlEnum, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::PixelTransfer(name, single(value)))
}

/// `glPixelTransferi(pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn pixel_transfer_integer(state: View<'_>, (GlEnum(name), GlInt(value)): (GlEnum, GlInt)) -> Result<Answer, Halt> {
    set(state, Command::PixelTransfer(name, value.number()))
}

/// `glPixelZoom(xfactor, yfactor)`。
///
/// # Errors
///
/// 無い。
pub fn pixel_zoom(state: View<'_>, (x, y): (SingleBits, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::PixelZoom([x, y].map(single)))
}
