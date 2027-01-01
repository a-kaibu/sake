//! 遠い分岐、呼び出し、復帰、IRET。

use super::MemRef;
use crate::state::Width;

/// コードセグメントをまたいで移る命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FarOp {
    /// JMP m16:16・m16:32・m16:64。
    Jump {
        /// オフセットの幅。
        width: Width,
        /// 遠いポインタの番地。
        src: MemRef,
    },
    /// CALL m16:16・m16:32・m16:64。
    Call {
        /// オフセットと積む語の幅。
        width: Width,
        /// 遠いポインタの番地。
        src: MemRef,
    },
    /// RETF と RETF imm16。
    Return {
        /// 下ろす語の幅。
        width: Width,
        /// 下ろした後に捨てるバイト数。
        release: u16,
    },
    /// IRET・IRETD・IRETQ。
    InterruptReturn {
        /// 下ろす語の幅。
        width: Width,
    },
}
