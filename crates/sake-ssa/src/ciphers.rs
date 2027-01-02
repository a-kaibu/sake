//! CPU の種類に依らない暗号の部品: AES の段の各演算と、桁上がりの無い積。AES は 128 ビットの演算で、積は一語の演算で作る。

use crate::exact::Floats;
use crate::ir::{Bin, Value};

mod aes;
mod carryless;
pub(crate) use self::aes::{Aes, UNROWS};
pub(crate) use self::carryless::Carryless;

/// バイトの番号の列 (`from` は、置くバイトの番号から取るバイトの番号)。
pub(crate) fn order<F: Fn(u8) -> u8>(from: F) -> [u8; 16] {
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15].map(from)
}

/// 暗号の命令を持ち上げる側。一語の演算を足せれば、AES と桁上がりの無い積を作れる。
pub(crate) trait Ciphers: Floats {
    /// 定数の一語。
    fn number(&mut self, value: u64) -> Value;

    /// 一語の二項演算の値。
    fn word(&mut self, op: Bin, a: Value, b: Value) -> Value;
}
