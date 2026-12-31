//! 引数の値がそのまま呼び出し ([`Command`]) になる関数。面を使わないので、その場で今の文脈に行う。

use sake_winapi::args::{CharByte, SingleBits};
use sake_winapi::portable::DoubleBits;
use sake_winapi::step::{Answer, Halt};

use crate::command::Command;
use crate::view::View;

pub mod attribute;
pub mod blend;
pub mod coords;
pub mod current;
pub mod fragment;
pub mod lighting;
pub mod pixels;
pub mod texels;
pub mod transform;
pub mod vertex;

/// 呼び出し `command` を行う (作っているリストがあれば取っておく)。値の無い関数の答え。
fn set(mut state: View<'_>, command: Command) -> Result<Answer, Halt> {
    state.set(command);
    Ok(Answer::new(0))
}

/// 単精度の小数の引数の値。
const fn single(SingleBits(bits): SingleBits) -> f32 {
    f32::from_bits(bits)
}

/// 倍精度の小数の引数の値。
const fn double(DoubleBits(bits): DoubleBits) -> f64 {
    f64::from_bits(bits)
}

/// GLboolean (一バイト) の引数の値。
const fn byte(CharByte(word): CharByte) -> u8 {
    word.to_le_bytes()[0]
}
