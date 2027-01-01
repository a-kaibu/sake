//! x86-64 のシグナルの枠 (rt_sigframe) の番地と並び (arch/x86/kernel/signal_64.c と同じ)。
//!
//! 枠は高い番地から、RSP の下の 128 バイトのレッドゾーンを空け、FXSAVE の 512 バイトの像 (64 バイトに揃える)、
//! rt_sigframe (戻り先、ucontext、siginfo) の順に置く。ハンドラの RSP は、8 を足すと 16 の倍数になる。

use sake_num::{Absent, OrAbsent as _};

use super::{AltStack, Cause};
use crate::userns::Ids;

/// レッドゾーンのバイト数。
const REDZONE: u64 = 128;
/// FXSAVE の像が取るバイト数。
const MATH: u64 = 512;
/// 像を揃える境。
const MATH_ALIGN: u64 = 64;
/// rt_sigframe のバイト数。
const FRAME: u64 = 440;
/// ucontext の、枠の中の位置。
pub const CONTEXT_AT: u64 = 8;
/// siginfo の、枠の中の位置。
pub const INFO_AT: u64 = 312;
/// ucontext のバイト数 (止めるシグナルまで)。
pub const CONTEXT_LEN: usize = 304;
/// siginfo のバイト数。
const INFO_LEN: usize = 128;
/// sigcontext の汎用レジスタの数 (R8 から R15、RDI、RSI、RBP、RBX、RDX、RAX、RCX、RSP、RIP)。
pub const GENERAL: usize = 17;
/// ucontext の uc_flags (UC_SIGCONTEXT_SS と UC_STRICT_RESTORE_SS。XSAVE の無い CPU は UC_FP_XSTATE を持たない)。
const UC_FLAGS: u64 = 6;
/// 利用者の 64 ビットのコードのセレクタ。
pub const CODE: u16 = 0x33;
/// 利用者のデータのセレクタ。
pub const DATA: u16 = 0x2B;

/// ハンドラに移る前の、スタックの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stacking {
    /// RSP。
    pub pointer: u64,
    /// 別のスタックへ移る設定の動作か (`SA_ONSTACK`)。
    pub alternate: bool,
    /// 今の別のスタック。
    pub stack: AltStack,
}

/// 枠の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// FXSAVE の像の番地。
    pub math: u64,
    /// rt_sigframe の番地。ハンドラの RSP。
    pub frame: u64,
}

impl Stacking {
    /// 枠の番地。別のスタックを使うのに収まらなければ `None`。
    ///
    /// # 契約
    /// - 後: 像は 64 バイトに揃い、枠の番地に 8 を足すと 16 の倍数。別のスタックに移るか乗っているときは、枠はその上 @test(a_frame_is_aligned_and_stays_on_its_stack)
    #[must_use]
    pub const fn place(self) -> Option<Place> {
        let below = self.pointer.wrapping_sub(REDZONE);
        let nested = self.stack.holds(self.pointer);
        let entering = self.alternate && self.stack.enabled() && !self.stack.holds(below);
        let top = if entering { self.stack.end() } else { below };
        let math = top.wrapping_sub(MATH) & !(MATH_ALIGN - 1);
        let frame = (math.wrapping_sub(FRAME) & !15).wrapping_sub(8);
        if (nested || entering) && !self.stack.covers(frame) { None } else { Some(Place { math, frame }) }
    }
}

/// sigcontext の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    /// R8 から R15、RDI、RSI、RBP、RBX、RDX、RAX、RCX、RSP、RIP。
    pub general: [u64; GENERAL],
    /// RFLAGS。
    pub flags: u64,
    /// CS。
    pub code: u16,
    /// SS。
    pub stack_selector: u16,
    /// 最後の例外の誤りの符号。
    pub error: u64,
    /// 最後の例外の番号。
    pub trap: u64,
    /// 最後のページの失敗の番地 (CR2)。
    pub address: u64,
    /// FXSAVE の像の番地 (0 なら x87・SSE の状態は無い)。
    pub math: u64,
}

/// ucontext の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UserContext {
    /// sigcontext。
    pub context: Context,
    /// 配る前の別のスタックの並び (stack_t の 24 バイト)。
    pub stack: [u8; 24],
    /// 配る前に止めていたシグナル。
    pub blocked: u64,
}

/// `words` の 8 バイトの並び。
fn words(words: &[u64]) -> impl Iterator<Item = u8> {
    words.iter().flat_map(|word| word.to_le_bytes())
}

impl UserContext {
    /// 枠に書く ucontext の並び。
    ///
    /// # 契約
    /// - 後: [`UserContext::read`] が同じ値を読む [`CONTEXT_LEN`] バイト @test(a_context_reads_back)
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let context = &self.context;
        let mut out: Vec<u8> = words(&[UC_FLAGS, 0]).collect();
        out.extend(self.stack);
        out.extend(words(&context.general));
        out.extend(words(&[context.flags]));
        // (GS と FS の欄は 0)
        for selector in [context.code, 0, 0, context.stack_selector] {
            out.extend(selector.to_le_bytes());
        }
        // (oldmask は止めていたシグナルの下の語)
        out.extend(words(&[context.error, context.trap, self.blocked, context.address, context.math]));
        out.extend(words(&[0; 8]));
        out.extend(words(&[self.blocked]));
        out
    }

    /// rt_sigreturn が読む ucontext。
    ///
    /// # 契約
    /// - 後: [`UserContext::bytes`] の並びの値 @test(a_context_reads_back)
    #[must_use]
    pub fn read(bytes: &[u8; CONTEXT_LEN]) -> UserContext {
        let word = |at: usize| u64::from_le_bytes(*bytes.get(at..).and_then(<[u8]>::first_chunk).absent(Absent::PastEnd, &[0; 8]));
        let half = |at: usize| u16::from_le_bytes(*bytes.get(at..).and_then(<[u8]>::first_chunk).absent(Absent::PastEnd, &[0; 2]));
        let mut general = [0; GENERAL];
        for (register, at) in general.iter_mut().zip((40..).step_by(8)) {
            *register = word(at);
        }
        let stack = *bytes.get(16..).and_then(<[u8]>::first_chunk).absent(Absent::PastEnd, &[0; 24]);
        let context = Context { general, flags: word(176), code: half(184), stack_selector: half(190), error: word(192), trap: word(200), address: word(216), math: word(224) };
        UserContext { context, stack, blocked: word(296) }
    }
}

/// siginfo の並び。
///
/// # 契約
/// - 後: 番号と原因の 128 バイト (64 ビットの並び)。利用者の番号は `users` で受ける側のもの @test(the_cause_is_written_as_siginfo)
#[must_use]
pub fn info(number: u8, cause: Cause, users: Ids) -> [u8; INFO_LEN] {
    let (code, fields): (u32, [u64; 4]) = match cause {
        Cause::Sent { process, user } => (0, [pair(process, users.seen(user)), 0, 0, 0]),
        // (SI_TKILL は -6)
        Cause::Directed { process, user } => (6_u32.wrapping_neg(), [pair(process, users.seen(user)), 0, 0, 0]),
        // (SI_KERNEL)
        Cause::Kernel => (0x80, [0; 4]),
        Cause::Child { code, process, user, status, ticks } => (code, [pair(process, users.seen(user)), status.into(), ticks.into(), 0]),
        // (ptrace の停止は、止まったプロセスの番号と利用者)
        Cause::Trapped { code, process, user } => (code, [pair(process, users.seen(user)), 0, 0, 0]),
        Cause::Fault { code, address } => (code, [address, 0, 0, 0]),
        Cause::Rewritten { info, .. } => return info.image(),
        // (SI_TIMER は -2)
        Cause::Timer { stamp, value, overrun } => (2_u32.wrapping_neg(), [pair(stamp.id, overrun), value, 0, 0]),
    };
    let mut out = [0; INFO_LEN];
    let bytes = u32::from(number).to_le_bytes().into_iter().chain([0; 4]).chain(code.to_le_bytes()).chain([0; 4]).chain(words(&fields));
    for (slot, byte) in out.iter_mut().zip(bytes) {
        *slot = byte;
    }
    out
}

/// 二つの 32 ビットの欄を並べた 64 ビット。
fn pair(low: u32, high: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

/// CPU の例外の後の、隠していない x87・SSE の例外 `pending` の si_code (FPE_FLT*)。
///
/// # 契約
/// - 後: 無効な操作、0 で割る、上あふれ、下あふれか非正規、他 (不正確) の順に最初のもの @test(the_first_pending_exception_names_the_code)
#[must_use]
pub const fn float_code(pending: u32) -> u32 {
    if pending & 0x01 != 0 {
        7
    } else if pending & 0x04 != 0 {
        3
    } else if pending & 0x08 != 0 {
        4
    } else if pending & 0x12 != 0 {
        5
    } else {
        6
    }
}

#[cfg(test)]
mod tests;
