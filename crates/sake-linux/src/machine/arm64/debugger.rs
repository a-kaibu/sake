//! Arm64 のスレッドの、`ptrace` から見た状態 (arch/arm64/kernel/ptrace.c の `struct user_pt_regs` と、
//! arch/arm64/kernel/signal.c の呼び出しのやり直し)。

use sake_linux_core::pidns::Shown;
use sake_linux_core::ptrace::hardware::Hardware;
use sake_linux_core::ptrace::arm_hardware::{ArmHardware, Bank};
use sake_arm64::{Nzcv, Size};
use sake_linux_core::ptrace::{Layout, Regset, Stop};
use sake_num::{Absent, OrAbsent as _};
use sake_linux_core::userns::{Global, Ids};

use crate::calls::Request;
use crate::end::Signal;
use crate::errno::Errno;
use crate::machine::{asm_generic_information, Debuggee, Interrupted, UserField};
use crate::run::failure;
use crate::signals::Cause;

use super::seen::NO_CALL;
use super::simd::SIMD_BYTES;
use super::{delivery::x, State};

/// execve の番号。
const EXECVE: u32 = 221;
/// restart_syscall の番号。
const RESTART_SYSCALL: u64 = 128;
/// `svc` の長さ。
const SVC_LEN: u64 = 4;
/// `si_code`: 一命令の実行の後の停止 (TRAP_TRACE)。
const TRAP_TRACE: u32 = 2;
/// 呼び出しの番号を置くレジスタ。
const NUMBER_REGISTER: u8 = 8;
/// 停止の向き (入り 0、出 1) を見せるレジスタ。
const DIRECTION_REGISTER: u8 = 7;
/// `struct user_pt_regs` の語の数 (x0 から x30、sp、pc、pstate)。
const WORDS: usize = 34;
/// `struct user_pt_regs` の中の位置。
const STACK: usize = 31;
const POINTER: usize = 32;
const PSTATE: usize = 33;
/// pstate の予約のビット (63:32、27:26、23:22、20:13、5)。書いても捨てる。
const RESERVED: u64 = 0xFFFF_FFFF_0CDF_E020;
/// pstate のモードと例外の遮りのビット (9:6、4:0)。利用者の 64 ビットの状態では全て 0。
const PRIVILEGED: u64 = 0x3DF;
/// pstate の N・Z・C・V。
const CONDITIONS: u64 = 0xF000_0000;
/// pstate の一命令の実行の印 (SS)。書いても捨てる。
const SINGLE_STEP: u64 = 1 << 21;

impl State {
    /// レジスタ `number` の値。
    fn read(&self, number: u8) -> u64 {
        x(number).map(|register| self.cpu.get(register)).absent(Absent::Omitted, 0)
    }

    fn write(&mut self, number: u8, value: u64) {
        if let Some(register) = x(number) {
            self.cpu.set(register, Size::X, value);
        }
    }

    /// 一命令を終えた。一命令ごとに止まるなら、その例外にする。
    pub(super) const fn stepped(&mut self) -> Option<Signal> {
        if !self.trace.stepping {
            return None;
        }
        (self.code, self.at) = (TRAP_TRACE, self.cpu.pc);
        // (例外から戻る命令が、排他の印を消す)
        self.cpu.reservation = None;
        Some(Signal::TRAP)
    }

    /// `struct user_pt_regs` の語。
    fn words(&self) -> [u64; WORDS] {
        let mut words = [0; WORDS];
        for (slot, number) in words.iter_mut().zip(0..=30_u8) {
            *slot = self.read(number);
        }
        for (at, value) in [(STACK, self.cpu.sp), (POINTER, self.cpu.pc), (PSTATE, self.cpu.nzcv.register() | self.trace.held)] {
            if let Some(slot) = words.get_mut(at) {
                *slot = value;
            }
        }
        words
    }

    /// 呼び出しの中の x0 を書いたら、最初の引数 (`orig_x0`) もそれになる。やり直しもこの値で行う。
    fn follow_original(&mut self) {
        if self.trace.follows && self.trace.number != NO_CALL {
            self.trace.original = self.read(0);
        }
    }

    /// やり直すために戻した呼び出しを、まだ追う側が別の所へ移していなければ、その戻し先。
    fn pending_restart(&mut self) -> Option<u64> {
        let rewound = self.trace.rewound.take()?;
        (rewound.restart == self.cpu.pc).then_some(rewound.restart)
    }
}

impl Debuggee for State {
    fn call(&self) -> Option<Request> {
        (self.trace.number != NO_CALL).then(|| Request {
            number: self.trace.number,
            arguments: [0, 1, 2, 3, 4, 5].map(|number| self.read(number)),
            pointer: self.cpu.sp,
            counter: self.cpu.pc,
        })
    }

    fn rollback(&mut self) {
        self.write(0, self.trace.original);
    }

    fn hardware(&mut self) -> Option<&mut Hardware> {
        None
    }

    fn forget_hardware(&mut self) {
        self.hardware = ArmHardware::default();
    }

    fn enter_call(&mut self) {
        // (x0 は引数のまま。番号が -1 の呼び出しだけ、先に -ENOSYS を答えにする)
        if self.trace.number == NO_CALL {
            self.write(0, failure(Errno::NoCall));
        }
    }

    fn registers(&self) -> Vec<u8> {
        self.words().iter().flat_map(|word| word.to_le_bytes()).collect()
    }

    fn set_registers(&mut self, bytes: &[u8]) -> Result<(), Errno> {
        let mut words = self.words();
        for (slot, eight) in words.iter_mut().zip(bytes.as_chunks::<8>().0) {
            *slot = u64::from_le_bytes(*eight);
        }
        let [.., stack, pointer, pstate] = words;
        let pstate = pstate & !RESERVED;
        if pstate & PRIVILEGED != 0 {
            return Err(Errno::Invalid);
        }
        for (number, value) in (0..=30_u8).zip(words) {
            self.write(number, value);
        }
        self.cpu.sp = stack;
        self.cpu.pc = pointer;
        self.cpu.nzcv = Nzcv::from_register(pstate);
        self.trace.held = pstate & !(CONDITIONS | SINGLE_STEP);
        self.follow_original();
        Ok(())
    }

    fn user_field(&self, _: u64) -> UserField {
        // (Arm64 に PEEKUSER と POKEUSER は無い)
        UserField::Outside
    }

    fn pointer(&self) -> u64 {
        self.cpu.pc
    }

    fn image(&self, set: Regset) -> Option<Vec<u8>> {
        match set {
            Regset::Float => Some(self.simd()),
            // (tpidr2_el0 は SME の CPU にだけある)
            Regset::ThreadLocal => Some([self.cpu.tpidr, 0].into_iter().flat_map(u64::to_le_bytes).collect()),
            Regset::CallNumber => Some(self.trace.number.to_le_bytes().to_vec()),
            Regset::Breakpoints => Some(self.hardware.image(Bank::Break)),
            Regset::Watchpoints => Some(self.hardware.image(Bank::Watch)),
            Regset::General | Regset::Extended | Regset::Unmeasured => None,
        }
    }

    fn set_image(&mut self, set: Regset, bytes: &[u8]) -> Option<Result<(), Errno>> {
        match set {
            Regset::Float => {
                self.set_simd(<&[u8; SIMD_BYTES]>::try_from(bytes).ok()?);
            }
            Regset::ThreadLocal => self.cpu.tpidr = u64::from_le_bytes(*bytes.first_chunk::<8>()?),
            Regset::CallNumber => {
                self.trace.number = u32::from_le_bytes(*bytes.first_chunk::<4>()?);
                self.follow_original();
            }
            Regset::Breakpoints => return Some(self.hardware.write(Bank::Break, bytes)),
            Regset::Watchpoints => return Some(self.hardware.write(Bank::Watch, bytes)),
            Regset::General | Regset::Extended | Regset::Unmeasured => return None,
        }
        Some(Ok(()))
    }

    fn layout(&self) -> Layout {
        Layout::Arm64
    }

    fn number(&self) -> u64 {
        i64::from(self.trace.number.cast_signed()).cast_unsigned()
    }

    fn arguments(&self) -> [u64; 6] {
        let [_, second, third, fourth, fifth, sixth] = [0, 1, 2, 3, 4, 5].map(|number| self.read(number));
        [self.trace.original, second, third, fourth, fifth, sixth]
    }

    fn result(&self) -> i64 {
        self.read(0).cast_signed()
    }

    fn stack(&self) -> u64 {
        self.cpu.sp
    }

    fn step(&mut self, next: Option<&[u8]>) {
        // (一命令ごとの実行を始め直すと、SS を立てる)
        if !self.trace.armed {
            self.trace.pending = false;
        }
        self.trace.armed = next.is_some();
        self.trace.stepping = next.is_some();
        if let Some(value) = self.trace.covered.take() {
            self.write(DIRECTION_REGISTER, value);
        }
    }

    fn halting(&mut self, stop: Stop) {
        self.trace.stepping = false;
        // (Linux の `update_syscall_orig_x0_after_ptrace`: 出の停止と、`siginfo` の無いグループの停止では替えない)
        self.trace.follows = !matches!(stop, Stop::Exit | Stop::Group(_));
        let direction = match stop {
            Stop::Entry => 0,
            Stop::Exit => 1,
            Stop::Signal(..) | Stop::Group(_) | Stop::Event(_) | Stop::Happened(..) => return,
        };
        self.trace.covered = Some(self.read(DIRECTION_REGISTER));
        self.write(DIRECTION_REGISTER, direction);
    }

    fn signalling(&mut self) {
        if self.trace.number == NO_CALL {
            return;
        }
        let answer = self.read(0);
        if let Some(kind) = [Interrupted::Restart, Interrupted::Unhandled, Interrupted::Block].into_iter().find(|kind| kind.value() == answer) {
            let restart = self.cpu.pc.wrapping_sub(SVC_LEN);
            self.write(0, self.trace.original);
            self.cpu.pc = restart;
            self.trace.rewind(kind, restart);
        }
        self.trace.number = NO_CALL;
    }

    fn stepped_call(&mut self, _: sake_linux_core::pidns::Shown, _: Global) -> Cause {
        // (一般の `user_single_step_report` は、SI_USER で送り主 0 の SIGTRAP を送る。シグナルとして配るので、停止は
        // `do_signal` の中になる)
        self.signalling();
        Cause::Sent { process: Shown::default(), user: Global::new(0) }
    }

    fn interrupted(&self) -> Option<Interrupted> {
        self.trace.rewound.map(|rewound| rewound.kind)
    }

    fn call_again(&mut self) {
        // (呼び出しの命令には、止まる前に戻した)
        self.trace.pending &= self.trace.rewound.take().is_none();
    }

    fn call_rest(&mut self) {
        if self.pending_restart().is_some() {
            self.trace.pending = false;
            self.write(NUMBER_REGISTER, RESTART_SYSCALL);
        }
    }

    fn call_failed(&mut self) {
        if let Some(restart) = self.pending_restart() {
            self.write(0, failure(Errno::Interrupted));
            self.cpu.pc = restart.wrapping_add(SVC_LEN);
        }
    }

    fn executed(&mut self) {
        (self.trace.number, self.trace.original) = (EXECVE, 0);
    }

    fn fault(&self) -> Cause {
        Cause::Fault { code: self.code, address: self.at }
    }

    fn information(&self, number: u32, cause: Cause, users: Ids) -> Vec<u8> {
        asm_generic_information(number, cause, users)
    }
}
