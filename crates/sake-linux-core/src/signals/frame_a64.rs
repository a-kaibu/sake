//! Arm64 のシグナルの枠の番地と並び (arch/arm64/kernel/signal.c と同じ)。
//!
//! 枠は高い番地から、戻り先の記録 (前の x29 と x30)、rt_sigframe (siginfo、ucontext) の順に置く。ハンドラの SP は
//! rt_sigframe の先頭で、x29 は戻り先の記録を指す。sigcontext の後の記録の列には、浮動小数点のレジスタと、
//! 最後の失敗の症候 (ESR) を置く。

mod records;
mod syndrome;

use sake_num::{Absent, OrAbsent as _};

use super::{AltStack, words};

pub use self::records::{EXTRA_MOST, Math, Parsed, RECORDS_LEN, Records, parse};
pub use self::syndrome::{Fault, Level, data_alignment, page, pc_alignment, sp_alignment};

/// rt_sigframe のバイト数。
pub const FRAME: u64 = 4688;
/// 戻り先の記録のバイト数。
const RECORD: u64 = 16;
/// ucontext の、枠の中の位置。
pub const CONTEXT_AT: u64 = 128;
/// ucontext の先頭から止めるシグナルまでのバイト数。
pub const HEAD_LEN: usize = 48;
/// sigcontext の、枠の中の位置。
pub const MACHINE_AT: u64 = CONTEXT_AT + 176;
/// sigcontext の記録の列より前のバイト数。
pub const MACHINE_LEN: usize = 280;
/// 記録の列の、枠の中の位置。
pub const RECORDS_AT: u64 = CONTEXT_AT + 464;
/// 汎用レジスタの数 (x0 から x30)。
pub const GENERAL: usize = 31;
/// 戻すことを拒む PSTATE の欄 (実行状態と例外レベルの欄と、D・A・I・F)。
const PRIVILEGED: u64 = 0x3DF;

/// 枠の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// rt_sigframe の番地。ハンドラの SP。
    pub frame: u64,
    /// 戻り先の記録の番地。ハンドラの x29。
    pub record: u64,
}

/// 枠の番地。`pointer` は SP で、`alternate` は別のスタックへ移る設定の動作か (`SA_ONSTACK`)。
///
/// Linux の Arm64 は、別のスタックに収まるかを調べない。収まらなければ下の番地へ書き、書けなければ失敗する。
///
/// # 契約
/// - 後: 番地はどちらも 16 の倍数で、記録は rt_sigframe のすぐ上 @test(a_frame_sits_below_the_stack_it_is_given)
#[must_use]
pub const fn place(pointer: u64, alternate: bool, stack: AltStack) -> Place {
    let top = match stack.entered(alternate, pointer) {
        Some(end) => end,
        None => pointer,
    };
    let record = top.wrapping_sub(RECORD) & !15;
    Place { frame: record.wrapping_sub(FRAME), record }
}

/// ucontext の先頭 (uc_flags、uc_link、uc_stack、uc_sigmask)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    /// 配る前の別のスタックの並び (stack_t の 24 バイト)。
    pub stack: [u8; 24],
    /// 配る前に止めていたシグナル。
    pub blocked: u64,
}

impl Head {
    /// 枠に書く並び。
    ///
    /// # 契約
    /// - 後: [`Head::read`] が同じ値を読む [`HEAD_LEN`] バイト @test(a_context_reads_back)
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let mut out: Vec<u8> = words(&[0, 0]).collect();
        out.extend(self.stack);
        out.extend(words(&[self.blocked]));
        out
    }

    /// rt_sigreturn が読む値。
    ///
    /// # 契約
    /// - 後: [`Head::bytes`] の並びの値 @test(a_context_reads_back)
    #[must_use]
    pub fn read(bytes: &[u8; HEAD_LEN]) -> Head {
        let stack = *bytes.get(16..).and_then(<[u8]>::first_chunk).absent(Absent::PastEnd, &[0; 24]);
        Head { stack, blocked: word(bytes, 40) }
    }
}

/// `bytes` の `at` からの 8 バイト。
fn word(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(*bytes.get(at..).and_then(<[u8]>::first_chunk).absent(Absent::PastEnd, &[0; 8]))
}

/// sigcontext の記録の列より前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    /// 最後の失敗の番地。
    pub fault_address: u64,
    /// x0 から x30。
    pub registers: [u64; GENERAL],
    /// SP。
    pub sp: u64,
    /// PC。
    pub pc: u64,
    /// PSTATE。
    pub pstate: u64,
}

impl Context {
    /// 枠に書く並び。
    ///
    /// # 契約
    /// - 後: [`Context::read`] が同じ値を読む [`MACHINE_LEN`] バイト @test(a_context_reads_back)
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let mut out: Vec<u8> = words(&[self.fault_address]).collect();
        out.extend(words(&self.registers));
        out.extend(words(&[self.sp, self.pc, self.pstate]));
        out
    }

    /// rt_sigreturn が読む値。
    ///
    /// # 契約
    /// - 後: [`Context::bytes`] の並びの値 @test(a_context_reads_back)
    #[must_use]
    pub fn read(bytes: &[u8; MACHINE_LEN]) -> Context {
        let mut registers = [0; GENERAL];
        for (register, at) in registers.iter_mut().zip((8..).step_by(8)) {
            *register = word(bytes, at);
        }
        Context { fault_address: word(bytes, 0), registers, sp: word(bytes, 256), pc: word(bytes, 264), pstate: word(bytes, 272) }
    }

    /// 戻してよい PSTATE か。
    ///
    /// # 契約
    /// - 後: 64 ビットの EL0 で、D・A・I・F が立っていなければ `true` @test(only_user_mode_states_are_restored)
    #[must_use]
    pub const fn returnable(&self) -> bool {
        self.pstate & PRIVILEGED == 0
    }
}

#[cfg(test)]
mod tests;
