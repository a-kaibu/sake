//! スタックへの積み下ろしの命令。

use super::{Place, Value};

/// スタックへの積み下ろし。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StackOp {
    /// スタックへ積む。
    Push {
        /// 値。
        src: Value,
    },
    /// スタックから下ろす。
    Pop {
        /// 宛先。
        dst: Place,
    },
    /// 8 つのレジスタ (`narrow` なら下の 16 ビット) を積む。
    Pushad {
        /// 0x66 の接頭辞で 16 ビットになる (PUSHA)。
        narrow: bool,
    },
    /// 8 つのレジスタ (`narrow` なら下の 16 ビット) を下ろす (ESP は捨てる)。
    Popad {
        /// 0x66 の接頭辞で 16 ビットになる (POPA)。
        narrow: bool,
    },
    /// EFLAGS (`narrow` なら下の 16 ビットの FLAGS) を積む。
    Pushf {
        /// 0x66 の接頭辞で 16 ビットになる (PUSHFW)。
        narrow: bool,
    },
    /// EFLAGS (`narrow` なら下の 16 ビットの FLAGS) を下ろす。
    Popf {
        /// 0x66 の接頭辞で 16 ビットになる (POPFW)。
        narrow: bool,
    },
}
