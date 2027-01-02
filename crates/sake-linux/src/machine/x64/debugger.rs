//! x86-64 のスレッドの、`ptrace` から見た状態 (arch/x86/kernel/ptrace.c の 64 ビットの並び)。

use sake_linux_core::userns::{Global, Ids};
use sake_cpu::{Flags, Masked};
use sake_cpu::alu::low32;
use sake_cpu::segmented::SegReg;
use sake_linux_core::ptrace::{Layout, Regset, Stop};
use sake_linux_core::ptrace::hardware::{Hardware, Hits, Stepped};
use sake_x64::exec::Exit;
use sake_x64::inst::Trap;
use sake_x64::Cpu;
use sake_x64::context::{self, FX_BYTES};
use sake_x64::Reg;

use crate::calls::Request;
use crate::errno::Errno;
use crate::run::failure;
use crate::machine::{asm_generic_information, each_changed, placed, Debuggee, Interrupted, UserField};
use crate::signals::Cause;

use super::{State, TASK_END};
use super::exception::Exception;
use crate::end::Signal;
use crate::machine::{Stop as Halted, TRAPPED_HARDWARE, TRAPPED_STEP};

/// `si_code`: 一命令ごとの停止が、システムコールの後 (TRAP_BRKPT)。
const AFTER_CALL: u32 = 1;
/// 呼び出しの中に居ないことを示す `orig_rax` (-1)。
pub(super) const NO_CALL: u64 = u64::MAX;
/// restart_syscall の番号。
pub(super) const RESTART_SYSCALL: u32 = 219;
/// execve の番号。
const EXECVE: u64 = 59;
/// `struct user_regs_struct` の語の数。
const WORDS: usize = 27;
/// `struct user_regs_struct` のバイト数。
const REGISTER_BYTES: u64 = 216;
/// `struct user` のバイト数。
const USER_BYTES: u64 = 928;
/// 追う側が替えられるフラグ (CF・PF・AF・ZF・SF・TF・DF・OF・NT・RF・AC)。
const WRITABLE_FLAGS: u32 = 0x0005_4DD5;
/// `syscall` の長さ。
const SYSCALL_LEN: u64 = 2;

/// 一般のレジスタと、その位置。
const GENERAL: [(usize, Reg); 15] = [
    (0, Reg::R15),
    (1, Reg::R14),
    (2, Reg::R13),
    (3, Reg::R12),
    (4, Reg::Rbp),
    (5, Reg::Rbx),
    (6, Reg::R11),
    (7, Reg::R10),
    (8, Reg::R9),
    (9, Reg::R8),
    (10, Reg::Rax),
    (11, Reg::Rcx),
    (12, Reg::Rdx),
    (13, Reg::Rsi),
    (14, Reg::Rdi),
];
/// `orig_rax` の位置。
const ORIGINAL: usize = 15;
/// RIP の位置。
const POINTER: usize = 16;
/// EFLAGS の位置。
const FLAGS: usize = 18;
/// RSP の位置。
const STACK: usize = 19;
/// FS と GS の基底の位置。
const BASES: [(usize, SegReg); 2] = [(21, SegReg::Fs), (22, SegReg::Gs)];
/// セグメントレジスタと、その位置。
const SEGMENTS: [(usize, SegReg); 6] = [(17, SegReg::Cs), (20, SegReg::Ss), (23, SegReg::Ds), (24, SegReg::Es), (25, SegReg::Fs), (26, SegReg::Gs)];

/// セグメントレジスタ `segment` に置けるセレクタか。CS と SS は空でない利用者のもの、他は空か利用者のもの。
const fn placeable(segment: SegReg, selector: u16) -> bool {
    let user = selector & 3 == 3;
    match segment {
        SegReg::Cs | SegReg::Ss => user,
        SegReg::Ds | SegReg::Es | SegReg::Fs | SegReg::Gs => user || selector == 0,
    }
}

impl State {
    /// `struct user_regs_struct` の語。
    fn words(&self) -> [u64; WORDS] {
        // (追う側の頼んだ TF は見せない)
        let hidden = if self.stepping { Flags::TF } else { 0 };
        let general = GENERAL.map(|(at, reg)| (at, self.cpu.reg(reg)));
        let segments = SEGMENTS.map(|(at, segment)| (at, u64::from(self.cpu.selectors.get(segment))));
        let [(fs, _), (gs, _)] = BASES;
        let others = [
            (fs, self.cpu.fs_base),
            (gs, self.cpu.gs_base),
            (ORIGINAL, self.original),
            (POINTER, self.cpu.rip),
            (STACK, self.cpu.reg(Reg::Rsp)),
            (FLAGS, u64::from(self.cpu.flags.bits() & !hidden)),
        ];
        placed(general.into_iter().chain(segments).chain(others))
    }

    /// 位置 `at` の欄を `value` にする。置けない値なら偽。
    fn put_word(&mut self, at: usize, value: u64) -> bool {
        if let Some((_, reg)) = GENERAL.iter().find(|(place, _)| *place == at) {
            self.cpu.set_reg(*reg, value);
        } else if let Some((_, segment)) = SEGMENTS.iter().find(|(place, _)| *place == at) {
            let [low, high, ..] = value.to_le_bytes();
            let selector = u16::from_le_bytes([low, high]);
            if !placeable(*segment, selector) {
                return false;
            }
            self.cpu.selectors.set(*segment, selector);
        } else if let Some((_, segment)) = BASES.iter().find(|(place, _)| *place == at) {
            if value >= TASK_END {
                return false;
            }
            match segment {
                SegReg::Fs => self.cpu.fs_base = value,
                SegReg::Es | SegReg::Cs | SegReg::Ss | SegReg::Ds | SegReg::Gs => self.cpu.gs_base = value,
            }
        } else {
            match at {
                ORIGINAL => self.original = value,
                POINTER => self.cpu.rip = value,
                STACK => self.cpu.set_reg(Reg::Rsp, value),
                FLAGS => self.cpu.flags = self.cpu.flags.with(Masked { mask: WRITABLE_FLAGS, value: low32(value) }),
                _ => {}
            }
        }
        true
    }

    /// x87 と SSE を FXSAVE の形の像にする。像の長さが違うか、MXCSR の予約のビットがあれば、何も変えずに偽。
    fn set_extended(&mut self, bytes: &[u8]) -> bool {
        let Ok(image) = <&[u8; FX_BYTES]>::try_from(bytes) else { return false };
        match context::restore(&mut self.cpu, image, true) {
            Ok(()) => true,
            Err(_) => false,
        }
    }
}

/// 進めた理由 `exit` と当たり `hits` の #DB の停止。当たりも一命令ごとの例外も無ければ `None`。
pub(super) fn trapped(cpu: &Cpu, hardware: &mut Hardware, exception: &mut Exception, (exit, hits): (&Exit, Hits)) -> Option<Halted> {
    let stepped = matches!(exit, Exit::Trap(Trap::SingleStep));
    // (失敗した命令は終わっていないので、データの当たりは無い)
    let hits = if stepped || matches!(exit, Exit::Budget) { hits } else { Hits::default() };
    if hits.is_empty() {
        if stepped {
            hardware.trapped(hits, Stepped::Single);
        }
        return None;
    }
    hardware.trapped(hits, if stepped { Stepped::Single } else { Stepped::Not });
    let code = if stepped { TRAPPED_STEP } else { TRAPPED_HARDWARE };
    *exception = Exception { trap: 1, error: 0, code, at: cpu.rip, faulting: cpu.flags.any(Flags::RF), ..*exception };
    Some(Halted::Failed(Signal::TRAP))
}

impl Debuggee for State {
    fn call(&self) -> Option<Request> {
        (self.original != NO_CALL).then(|| Request {
            // (カーネルは番号を int で受けるので、下の 32 ビットだけを見る)
            number: low32(self.original),
            arguments: self.arguments(),
            pointer: self.cpu.reg(Reg::Rsp),
            counter: self.cpu.rip,
        })
    }

    fn rollback(&mut self) {
        self.cpu.set_reg(Reg::Rax, self.original);
    }

    fn enter_call(&mut self) {
        // (-ENOSYS)
        self.cpu.set_reg(Reg::Rax, 38_u64.wrapping_neg());
    }

    fn registers(&self) -> Vec<u8> {
        self.words().iter().flat_map(|word| word.to_le_bytes()).collect()
    }

    fn set_registers(&mut self, bytes: &[u8]) -> Result<(), Errno> {
        // (欄を順に置き、置けない欄で止まる。手前の欄は替わったまま)
        let now = self.words();
        let wanted = bytes.as_chunks::<8>().0.iter().map(|eight| u64::from_le_bytes(*eight));
        each_changed(wanted.zip(now), |at, value| self.put_word(at, value))
    }

    fn user_field(&self, offset: u64) -> UserField {
        if offset < REGISTER_BYTES {
            UserField::Register
        } else if Layout::X64.debug_register(offset).is_some() {
            UserField::Debug
        } else if offset < USER_BYTES {
            UserField::ReadOnly
        } else {
            UserField::Outside
        }
    }

    fn pointer(&self) -> u64 {
        self.cpu.rip
    }

    fn image(&self, set: Regset) -> Option<Vec<u8>> {
        match set {
            Regset::Float | Regset::Extended => Some(context::saved(&self.cpu, true).to_vec()),
            Regset::General | Regset::ThreadLocal | Regset::CallNumber | Regset::Unmeasured => None,
        }
    }

    fn set_image(&mut self, set: Regset, bytes: &[u8]) -> Option<Result<(), Errno>> {
        match set {
            Regset::Float | Regset::Extended => Some(if self.set_extended(bytes) { Ok(()) } else { Err(Errno::Invalid) }),
            Regset::General | Regset::ThreadLocal | Regset::CallNumber | Regset::Unmeasured => None,
        }
    }

    fn layout(&self) -> Layout {
        Layout::X64
    }

    fn number(&self) -> u64 {
        self.original
    }

    fn arguments(&self) -> [u64; 6] {
        [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::R10, Reg::R8, Reg::R9].map(|reg| self.cpu.reg(reg))
    }

    fn result(&self) -> i64 {
        self.cpu.reg(Reg::Rax).cast_signed()
    }

    fn stack(&self) -> u64 {
        self.cpu.reg(Reg::Rsp)
    }

    fn step(&mut self, next: Option<&[u8]>) {
        // (ゲストが自分で立てた TF は落とさない)
        if let Some(code) = next {
            self.stepping = !Layout::X64.loads_flags(code) && (self.stepping || !self.cpu.flags.any(Flags::TF));
            self.cpu.flags = self.cpu.flags.with(Masked { mask: Flags::TF, value: Flags::TF });
        } else if self.stepping {
            self.cpu.flags = self.cpu.flags.with(Masked { mask: Flags::TF, value: 0 });
            self.stepping = false;
        }
    }

    fn interrupted(&self) -> Option<Interrupted> {
        if self.original == NO_CALL {
            return None;
        }
        let answer = self.cpu.reg(Reg::Rax);
        [Interrupted::Restart, Interrupted::Unhandled, Interrupted::Block].into_iter().find(|kind| kind.value() == answer)
    }

    fn call_again(&mut self) {
        self.cpu.set_reg(Reg::Rax, self.original);
        self.cpu.rip = self.cpu.rip.wrapping_sub(SYSCALL_LEN);
    }

    fn call_rest(&mut self) {
        self.cpu.set_reg(Reg::Rax, u64::from(RESTART_SYSCALL));
        self.cpu.rip = self.cpu.rip.wrapping_sub(SYSCALL_LEN);
    }

    fn call_failed(&mut self) {
        self.cpu.set_reg(Reg::Rax, failure(Errno::Interrupted));
    }

    fn halting(&mut self, _: Stop) {
        // (止まっている間は、追う側の頼んだ TF を落とす)
        self.step(None);
    }

    fn signalling(&mut self) {}

    fn hardware(&mut self) -> Option<&mut Hardware> {
        Some(&mut self.hardware)
    }

    fn stepped_call(&mut self, thread: u32, user: Global) -> Cause {
        Cause::Trapped { code: AFTER_CALL, process: thread, user }
    }

    fn executed(&mut self) {
        self.original = EXECVE;
    }

    fn fault(&self) -> Cause {
        Cause::Fault { code: self.exception.code, address: self.exception.at }
    }

    fn information(&self, number: u32, cause: Cause, users: Ids) -> Vec<u8> {
        asm_generic_information(number, cause, users)
    }
}
