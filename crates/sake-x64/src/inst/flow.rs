//! 分岐とスタックの命令。

use sake_cpu::alu::Cond;
use sake_cpu::inst::LoopKind;

use super::{AddrSize, Place, Target, Value};
use crate::state::Width;

/// 分岐・呼び出し・復帰。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Branch {
    /// 呼び出し。
    Call {
        /// 分岐先。
        target: Target,
    },
    /// 分岐。
    Jmp {
        /// 分岐先。
        target: Target,
    },
    /// 条件つきの分岐。
    Jcc {
        /// 条件。
        cond: Cond,
        /// 分岐先。
        target: u64,
    },
    /// RCX (ECX) を使う分岐。
    Loop {
        /// 種類。
        kind: LoopKind,
        /// 分岐先。
        target: u64,
        /// カウンターの幅。
        addr: AddrSize,
    },
    /// 復帰。
    Ret {
        /// 戻り先を下ろした後に、さらに進めるバイト数。
        pop: u16,
    },
}

/// スタックの出し入れ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stack {
    /// 積む。
    Push {
        /// 幅 (16 か 64)。
        width: Width,
        /// 値。
        src: Value,
    },
    /// 下ろす。
    Pop {
        /// 幅 (16 か 64)。
        width: Width,
        /// 書く場所。
        dst: Place,
    },
    /// フラグを積む (PUSHFQ・PUSHFW)。
    Pushf {
        /// 幅 (16 か 64)。
        width: Width,
    },
    /// フラグを下ろす (POPFQ・POPFW)。
    Popf {
        /// 幅 (16 か 64)。
        width: Width,
    },
    /// スタックの枠を畳む (LEAVE)。
    Leave {
        /// 幅 (16 か 64)。
        width: Width,
    },
}
