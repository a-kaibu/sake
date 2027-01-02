//! i386 のスレッドの、`ptrace` から見た状態 (arch/x86/kernel/ptrace.c の 32 ビットの並び)。

use sake_linux_core::userns::{Global, Ids};
use sake_cpu::alu::low32;
use sake_cpu::context;
use sake_cpu::segmented::SegReg;
use sake_cpu::{Flags, Masked, Reg};
use sake_linux_core::ptrace::{Layout, Regset, Stop};
use sake_linux_core::ptrace::hardware::{Hardware, Hits, Stepped};
use sake_cpu::exec::Exit;
use sake_cpu::inst::Trap;
use sake_cpu::Cpu;

use crate::calls::Request;
use crate::errno::Errno;
use crate::run::failure;
use crate::machine::{each_changed, placed, Debuggee, Interrupted, UserField};
use crate::signals::Cause;

use super::{State, frame};
use super::exception::Exception;
use crate::end::Signal;
use crate::machine::{Stop as Halted, TRAPPED_HARDWARE, TRAPPED_STEP};

/// `si_code`: 一命令ごとの停止が、システムコールの後 (TRAP_BRKPT)。
const AFTER_CALL: u32 = 1;
/// 呼び出しの中に居ないことを示す `orig_eax` (-1)。
pub(super) const NO_CALL: u32 = u32::MAX;
/// restart_syscall の番号。
pub(super) const RESTART_SYSCALL: u32 = 0;
/// execve の番号。
const EXECVE: u32 = 11;
/// `struct user32` のレジスタの後ろの欄のうち、デバッグレジスタの位置。
/// `struct user32` の最後に触れられる位置 (Linux は大きさちょうどの位置も許す)。
const USER_END: u64 = 284;
/// `struct user_regs_struct` の語の数。
const WORDS: usize = 17;
/// `struct user_regs_struct` のバイト数。
const REGISTER_BYTES: u64 = 68;
/// 追う側が替えられるフラグ (CF・PF・AF・ZF・SF・TF・DF・OF・NT・RF・AC)。
const WRITABLE_FLAGS: u32 = 0x0005_4DD5;
/// `int 0x80` のバイト数。
const INTERRUPT_LEN: u32 = 2;

/// `orig_eax` の位置。
const ORIGINAL: usize = 11;

/// 一般のレジスタと、その位置。
const GENERAL: [(usize, Reg); 8] = [(0, Reg::Ebx), (1, Reg::Ecx), (2, Reg::Edx), (3, Reg::Esi), (4, Reg::Edi), (5, Reg::Ebp), (6, Reg::Eax), (15, Reg::Esp)];
/// セグメントレジスタと、その位置。
const SEGMENTS: [(usize, SegReg); 6] = [(7, SegReg::Ds), (8, SegReg::Es), (9, SegReg::Fs), (10, SegReg::Gs), (13, SegReg::Cs), (16, SegReg::Ss)];
/// EIP の位置。
const POINTER: usize = 12;
/// EFLAGS の位置。
const FLAGS: usize = 14;

impl State {
    /// `struct user_regs_struct` の語。
    fn words(&self) -> [u32; WORDS] {
        // (追う側の頼んだ TF は見せない)
        let hidden = if self.stepping { Flags::TF } else { 0 };
        let general = GENERAL.map(|(at, reg)| (at, self.cpu.reg(reg)));
        let segments = SEGMENTS.map(|(at, segment)| (at, self.cpu.selectors.get(segment).into()));
        let others = [(ORIGINAL, self.original), (POINTER, self.cpu.eip), (FLAGS, self.cpu.flags.bits() & !hidden)];
        placed(general.into_iter().chain(segments).chain(others))
    }

    /// 位置 `at` の欄を `value` にする。置けないセレクタなら偽。
    fn put_word(&mut self, at: usize, value: u32) -> bool {
        if let Some((_, segment)) = SEGMENTS.iter().find(|(place, _)| *place == at) {
            let [low, high, ..] = value.to_le_bytes();
            let selector = u16::from_le_bytes([low, high]);
            if selector == self.cpu.selectors.get(*segment) {
                return true;
            }
            // (コードとスタックのセグメントは替えられない)
            if matches!(segment, SegReg::Cs | SegReg::Ss) {
                return false;
            }
            let Ok(base) = self.segments.resolve(*segment, selector) else { return false };
            self.cpu.set_segment(*segment, selector, base);
        } else if let Some((_, reg)) = GENERAL.iter().find(|(place, _)| *place == at) {
            self.cpu.set_reg(*reg, value);
        } else {
            match at {
                ORIGINAL => self.original = value,
                POINTER => self.cpu.eip = value,
                FLAGS => self.cpu.flags = self.cpu.flags.with(Masked { mask: WRITABLE_FLAGS, value }),
                _ => {}
            }
        }
        true
    }

    /// x87 の FNSAVE の形 (108 バイト)。
    fn floats(&self) -> Vec<u8> {
        let mut header = context::saved(&self.cpu.fpu);
        // (FCS はコードのセレクタ、FDS はデータのセレクタで上の半分は 1)
        let [code, data] = [SegReg::Cs, SegReg::Ds].map(|segment| u32::from(self.cpu.selectors.get(segment)));
        for (slot, word) in header.as_chunks_mut::<4>().0.iter_mut().zip(0_u32..) {
            match word {
                4 => *slot = code.to_le_bytes(),
                6 => *slot = (0xFFFF_0000 | data).to_le_bytes(),
                _ => {}
            }
        }
        header.to_vec()
    }

    /// x87 を FNSAVE の形の像にする。像の長さが違えば偽。
    fn set_floats(&mut self, bytes: &[u8]) -> bool {
        let Ok(image) = <&[u8; context::SAVE_BYTES]>::try_from(bytes) else { return false };
        context::restore(&mut self.cpu.fpu, image);
        true
    }

    /// x87 と SSE を FXSAVE の形の像にする。像の長さが違うか、MXCSR の予約のビットがあれば、何も変えずに偽。
    fn set_extended(&mut self, bytes: &[u8]) -> bool {
        let Ok(image) = <&[u8; context::FX_BYTES]>::try_from(bytes) else { return false };
        match self.cpu.fx_restore(image) {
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
    *exception = Exception { trap: 1, error: 0, code, at: cpu.eip, faulting: cpu.flags.any(Flags::RF), ..*exception };
    Some(Halted::Failed(Signal::TRAP))
}

impl Debuggee for State {
    fn call(&self) -> Option<Request> {
        (self.original != NO_CALL).then(|| Request {
            number: self.original,
            arguments: self.arguments(),
            pointer: self.cpu.reg(Reg::Esp).into(),
            counter: self.cpu.eip.into(),
        })
    }

    fn rollback(&mut self) {
        self.cpu.set_reg(Reg::Eax, self.original);
    }

    fn enter_call(&mut self) {
        // (-ENOSYS)
        self.cpu.set_reg(Reg::Eax, 38_u32.wrapping_neg());
    }

    fn registers(&self) -> Vec<u8> {
        frame::bytes(&self.words())
    }

    fn set_registers(&mut self, bytes: &[u8]) -> Result<(), Errno> {
        // (欄を順に置き、置けない欄で止まる。手前の欄は替わったまま)
        let now = self.words();
        let wanted = bytes.as_chunks::<4>().0.iter().map(|four| u32::from_le_bytes(*four));
        each_changed(wanted.zip(now), |at, value| self.put_word(at, value))
    }

    fn user_field(&self, offset: u64) -> UserField {
        if offset < REGISTER_BYTES {
            UserField::Register
        } else if Layout::I386.debug_register(offset).is_some() {
            UserField::Debug
        } else if offset <= USER_END {
            UserField::Unused
        } else {
            UserField::Outside
        }
    }

    fn pointer(&self) -> u64 {
        self.cpu.eip.into()
    }

    fn image(&self, set: Regset) -> Option<Vec<u8>> {
        match set {
            Regset::Float => Some(self.floats()),
            Regset::Extended => Some(context::fx_saved(&self.cpu.fpu, &self.cpu.sse).to_vec()),
            Regset::General | Regset::ThreadLocal | Regset::CallNumber | Regset::Unmeasured => None,
        }
    }

    fn set_image(&mut self, set: Regset, bytes: &[u8]) -> Option<Result<(), Errno>> {
        let (placed, refusal) = match set {
            Regset::Float => (self.set_floats(bytes), Errno::Io),
            Regset::Extended => (self.set_extended(bytes), Errno::Invalid),
            Regset::General | Regset::ThreadLocal | Regset::CallNumber | Regset::Unmeasured => return None,
        };
        Some(if placed { Ok(()) } else { Err(refusal) })
    }

    fn layout(&self) -> Layout {
        Layout::I386
    }

    fn number(&self) -> u64 {
        i64::from(self.original.cast_signed()).cast_unsigned()
    }

    fn arguments(&self) -> [u64; 6] {
        [Reg::Ebx, Reg::Ecx, Reg::Edx, Reg::Esi, Reg::Edi, Reg::Ebp].map(|reg| self.cpu.reg(reg).into())
    }

    fn result(&self) -> i64 {
        self.cpu.reg(Reg::Eax).cast_signed().into()
    }

    fn stack(&self) -> u64 {
        self.cpu.reg(Reg::Esp).into()
    }

    fn step(&mut self, next: Option<&[u8]>) {
        // (ゲストが自分で立てた TF は落とさない)
        if let Some(code) = next {
            self.stepping = !Layout::I386.loads_flags(code) && (self.stepping || !self.cpu.flags.any(Flags::TF));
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
        let answer = self.cpu.reg(Reg::Eax);
        [Interrupted::Restart, Interrupted::Unhandled, Interrupted::Block].into_iter().find(|kind| low32(kind.value()) == answer)
    }

    fn call_again(&mut self) {
        self.cpu.set_reg(Reg::Eax, self.original);
        self.cpu.eip = self.cpu.eip.wrapping_sub(INTERRUPT_LEN);
    }

    fn call_rest(&mut self) {
        self.cpu.set_reg(Reg::Eax, RESTART_SYSCALL);
        self.cpu.eip = self.cpu.eip.wrapping_sub(INTERRUPT_LEN);
    }

    fn call_failed(&mut self) {
        self.cpu.set_reg(Reg::Eax, low32(failure(Errno::Interrupted)));
    }

    fn halting(&mut self, _: Stop) {
        // (止まっている間は、追う側の頼んだ TF を落とす)
        self.step(None);
    }

    fn hardware(&mut self) -> Option<&mut Hardware> {
        Some(&mut self.hardware)
    }

    fn signalling(&mut self) {}

    fn stepped_call(&mut self, thread: u32, user: Global) -> Cause {
        Cause::Trapped { code: AFTER_CALL, process: thread, user }
    }

    fn executed(&mut self) {
        self.original = EXECVE;
    }

    fn fault(&self) -> Cause {
        Cause::Fault { code: self.exception.code, address: self.exception.at.into() }
    }

    fn information(&self, number: u32, cause: Cause, users: Ids) -> Vec<u8> {
        let [low, ..] = number.to_le_bytes();
        frame::info(low, cause, users)
    }
}
