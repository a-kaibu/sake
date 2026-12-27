//! 一度で済む関数の表の行の欄を、処理の関数の型から出す。

use sake_winapi::step::{Answer, Halt};
use crate::win::portable::{Class, PortableArgs};

/// 一度で済む関数の引数の数。
#[must_use]
pub const fn args_of<V, A: PortableArgs>(_: fn(V, A) -> Result<Answer, Halt>) -> u8 {
    A::ARGS
}

/// 一度で済む関数の x64 のスロットの数。
#[must_use]
pub const fn wide_args_of<V, A: PortableArgs>(_: fn(V, A) -> Result<Answer, Halt>) -> u8 {
    A::WIDE_ARGS
}

/// 一度で済む関数の、引数の読み方。
#[must_use]
pub const fn classes_of<V, A: PortableArgs>(_: fn(V, A) -> Result<Answer, Halt>) -> fn() -> Vec<Class> {
    A::classes
}
