//! 次に実行する番地を決める命令。

use super::Cond;
use crate::state::{Gpr, Size};

/// レジスタの値へ飛ぶ命令の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JumpKind {
    /// 飛ぶだけ (BR)。
    Jump,
    /// 戻り先を X30 に書く (BLR)。
    Call,
    /// 関数から戻る (RET。動作は飛ぶだけで、分岐の予測への知らせが違う)。
    Return,
}

/// 次に実行する番地を決める命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Branch {
    /// PC から `offset` 離れた番地へ飛ぶ (B・BL)。
    Always {
        /// 戻り先を X30 に書くか (BL)。
        link: bool,
        /// 足す量 (2 の補数、4 の倍数)。
        offset: u64,
    },
    /// 条件が成り立てば飛ぶ (B.cond)。
    If {
        /// 条件。
        cond: Cond,
        /// 足す量 (2 の補数、4 の倍数)。
        offset: u64,
    },
    /// レジスタが 0 か (`nonzero` なら 0 でないか) で飛ぶ (CBZ・CBNZ)。
    Compare {
        /// 0 でないときに飛ぶか。
        nonzero: bool,
        /// 幅。
        size: Size,
        /// 調べるレジスタ。
        rt: Gpr,
        /// 足す量 (2 の補数、4 の倍数)。
        offset: u64,
    },
    /// レジスタの一つのビットが 0 か (`nonzero` なら 1 か) で飛ぶ (TBZ・TBNZ)。
    Test {
        /// 1 のときに飛ぶか。
        nonzero: bool,
        /// 調べるレジスタ。
        rt: Gpr,
        /// ビットの位置 (0 から 63)。
        bit: u32,
        /// 足す量 (2 の補数、4 の倍数)。
        offset: u64,
    },
    /// レジスタの値へ飛ぶ。
    Register {
        /// 種類。
        kind: JumpKind,
        /// 飛ぶ先。
        rn: Gpr,
    },
}
