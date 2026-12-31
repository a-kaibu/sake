//! ハンドラに渡すスタックの形 (XNU の x86-64 の `sendsig`。kikizake の `signal_stack`・`fault_frames` の答え) と、
//! 戻りの `sigreturn` が読む中身。
//!
//! 高い番地から、使わない 128 バイト (中断したスタックのとき)、`ucontext` (56 バイト)、`siginfo` (104 バイト)、
//! `mcontext` (1032 バイト)。`uc_stack.ss_sp` は `mcontext` より下の、16 で割って 8 余る番地で、ハンドラの入り口の
//! RSP はその 16 バイト下。

use sake_num::{Absent, OrAbsent as _, field};

/// `ucontext` のバイト数。
pub const CONTEXT_BYTES: u64 = 56;
/// `siginfo` のバイト数。
pub const INFO_BYTES: u64 = 104;
/// `mcontext` (AVX の形) のバイト数。
pub const MACHINE_BYTES: u64 = 1032;
/// 中断したスタックで使わずに残すバイト数 (red zone)。
const RED_ZONE: u64 = 128;
/// `mcontext` の中の汎用レジスタの始まり。
const REGISTERS_AT: usize = 16;
/// `mcontext` の中の FXSAVE の像の始まり。
const FLOAT_AT: usize = 192;
/// ユーザーのコードのセレクタ。
const CODE_SELECTOR: u64 = 0x2B;

/// 汎用レジスタ、RIP、RFLAGS。並びは `mcontext` の順 (rax rbx rcx rdx rdi rsi rbp rsp r8 から r15)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Registers {
    /// rax rbx rcx rdx rdi rsi rbp rsp r8 ... r15。
    pub general: [u64; 16],
    /// 次の命令。
    pub rip: u64,
    /// RFLAGS。
    pub flags: u64,
}

/// 割り込んだ場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interrupted {
    /// レジスタ。
    pub registers: Registers,
    /// FXSAVE の像。
    pub float: [u8; 512],
    /// 例外の番号、誤りの符号、ページの番地 (例外でなければ 0)。
    pub trap: Trapped,
}

/// 例外の中身 (`mcontext` の `es`)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Trapped {
    /// 例外の番号。
    pub number: u16,
    /// 誤りの符号。
    pub code: u32,
    /// ページの番地。
    pub address: u64,
}

/// `siginfo_t` の中身。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Info {
    /// `si_signo`。
    pub number: u32,
    /// `si_code`。
    pub code: u32,
    /// `si_pid`。
    pub pid: u32,
    /// `si_uid`。
    pub uid: u32,
    /// `si_status`。
    pub status: u32,
    /// `si_addr`。
    pub address: u64,
}

/// ハンドラが戻るときに戻す状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Saved {
    /// 別のスタックの上にいた。
    pub on_stack: bool,
    /// 呼ぶ前のマスク。
    pub mask: u32,
    /// 別のスタックの大きさ (使わなければ 0) と旗。
    pub stack_size: u64,
    /// 別のスタックの旗。
    pub stack_flags: u32,
}

/// 置く番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// `ucontext` の番地 (ハンドラの三つめの引数)。
    pub context: u64,
    /// `siginfo` の番地 (二つめの引数)。
    pub info: u64,
    /// `mcontext` の番地。
    pub machine: u64,
    /// `uc_stack.ss_sp` の値。`sigreturn` へ渡すために、ここに `ucontext` の番地を置く。
    pub base: u64,
    /// ハンドラの入り口の RSP。ここに戻り先を置く。
    pub entry: u64,
}

/// 割り込んだ RSP (`top` が無い) か別のスタックの上の端 `top` に置く番地。
///
/// # 契約
/// - 後: 全て割り込んだ場所の下 (red zone を避ける) にあり、重ならず、`base` は 16 で割って 8 余る
///   @test(the_frame_lies_below_without_overlap) @test(the_frame_is_where_macos_puts_it)
#[must_use]
pub const fn layout(rsp: u64, top: Option<u64>) -> Layout {
    let below = match top {
        Some(top) => top.wrapping_sub(RED_ZONE),
        None => rsp.wrapping_sub(RED_ZONE),
    };
    let context = below.wrapping_sub(CONTEXT_BYTES);
    let info = context.wrapping_sub(INFO_BYTES);
    let machine = info.wrapping_sub(MACHINE_BYTES);
    let base = (machine.wrapping_sub(16) & !15).wrapping_sub(8);
    Layout { context, info, machine, base, entry: base.wrapping_sub(16) }
}

fn put(out: &mut [u8], at: usize, bytes: &[u8]) {
    for (slot, byte) in out.iter_mut().skip(at).zip(bytes) {
        *slot = *byte;
    }
}

/// `ucontext` の 56 バイト。
#[must_use]
pub fn context(layout: Layout, saved: Saved) -> [u8; 56] {
    let mut out = [0u8; 56];
    put(&mut out, 0, &u32::from(saved.on_stack).to_le_bytes());
    put(&mut out, 4, &saved.mask.to_le_bytes());
    put(&mut out, 8, &layout.base.to_le_bytes());
    put(&mut out, 16, &saved.stack_size.to_le_bytes());
    put(&mut out, 24, &saved.stack_flags.to_le_bytes());
    put(&mut out, 40, &MACHINE_BYTES.to_le_bytes());
    put(&mut out, 48, &layout.machine.to_le_bytes());
    out
}

/// `siginfo` の 104 バイト。
#[must_use]
pub fn info(info: Info) -> [u8; 104] {
    let mut out = [0u8; 104];
    for (at, value) in [(0, info.number), (8, info.code), (12, info.pid), (16, info.uid), (20, info.status)] {
        put(&mut out, at, &value.to_le_bytes());
    }
    put(&mut out, 24, &info.address.to_le_bytes());
    out
}

/// `mcontext` の 1032 バイト。
#[must_use]
pub fn machine(interrupted: &Interrupted) -> [u8; 1032] {
    let mut out = [0u8; 1032];
    let trap = interrupted.trap;
    put(&mut out, 0, &trap.number.to_le_bytes());
    put(&mut out, 4, &trap.code.to_le_bytes());
    put(&mut out, 8, &trap.address.to_le_bytes());
    let registers = interrupted.registers;
    let tail = [registers.rip, registers.flags, CODE_SELECTOR, 0, 0];
    let values = registers.general.into_iter().chain(tail);
    for (slot, value) in out.get_mut(REGISTERS_AT..).into_iter().flat_map(|rest| rest.as_chunks_mut::<8>().0.iter_mut()).zip(values) {
        *slot = value.to_le_bytes();
    }
    put(&mut out, FLOAT_AT, &interrupted.float);
    out
}

/// `sigreturn` が、ハンドラの変えたかもしれない `ucontext` と `mcontext` から戻すもの。
///
/// # 契約
/// - 後: [`context`] と [`machine`] で置いたものを読む @test(what_is_put_is_read_back)
#[must_use]
pub fn restored(context: &[u8; 56], machine: &[u8; 1032]) -> (Registers, [u8; 512], Saved) {
    let mut values = machine.get(REGISTERS_AT..).into_iter().flat_map(|rest| rest.as_chunks::<8>().0.iter()).map(|slot| u64::from_le_bytes(*slot));
    let mut registers = Registers::default();
    for (slot, value) in registers.general.iter_mut().zip(values.by_ref()) {
        *slot = value;
    }
    registers.rip = values.next().absent(Absent::PastEnd, 0);
    registers.flags = values.next().absent(Absent::PastEnd, 0);
    let saved = Saved {
        on_stack: u32::from_le_bytes(field(context, 0)) != 0,
        mask: u32::from_le_bytes(field(context, 4)),
        stack_size: u64::from_le_bytes(field(context, 16)),
        stack_flags: u32::from_le_bytes(field(context, 24)),
    };
    (registers, field(machine, FLOAT_AT), saved)
}
