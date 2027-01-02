//! SSE の命令のオペランド。

use crate::inst::MemRef;
use crate::state::XmmReg;

/// XMM レジスタかメモリのオペランド (ModRM の r/m の側)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Xmm {
    /// レジスタ。
    Reg(XmmReg),
    /// メモリ。
    Mem(MemRef),
}
