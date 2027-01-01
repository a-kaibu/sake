//! Arm64 のスレッドの、`ptrace` から見た状態 (arch/arm64/kernel/ptrace.c の `struct user_pt_regs` と、
//! arch/arm64/kernel/signal.c の呼び出しのやり直し)。

use sake_arm64::fp::{Control, Status};
use sake_arm64::{Nzcv, Size, Vreg};
use sake_linux_core::ptrace::{Layout, Regset, Stop};
use sake_num::{Absent, OrAbsent as _};
use sake_linux_core::userns::{Global, Ids};

use crate::calls::Request;
use crate::end::Signal;
use crate::errno::Errno;
use crate::machine::{asm_generic_information, Debuggee, Interrupted, UserField};
use crate::run::failure;
use crate::signals::Cause;

use super::{delivery::x, State};

/// 呼び出しの中に居ないことを示す番号 (-1)。
const NO_CALL: u32 = u32::MAX;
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
/// `struct user_fpsimd_state` のバイト数。
const SIMD_BYTES: usize = 528;

/// 中断した呼び出しを、やり直す状態に戻したこと。
#[derive(Clone, Copy, Debug)]
struct Rewound {
    kind: Interrupted,
    /// やり直すときに実行する `svc` の番地。
    restart: u64,
}

/// CPU に無い、`ptrace` に見える状態。
#[derive(Clone, Copy, Debug)]
pub(super) struct Seen {
    /// 実行している呼び出しの番号 (`syscallno`)。呼び出しの中に居なければ `NO_CALL`。
    number: u32,
    /// 呼び出しに入ったときの x0 (`orig_x0`)。
    original: u64,
    /// システムコールの停止の向き。
    direction: Option<u64>,
    /// 一命令ごとに止まるか。
    stepping: bool,
    rewound: Option<Rewound>,
    /// 追う側が書いた、CPU の持たない pstate のビット (BTYPE・SSBS・DIT・TCO)。
    held: u64,
    /// 追う側が書いた FPSIMD の状態の末尾の予約の語。
    reserved: [u8; 8],
    /// 追う側が書いた FPSR と FPCR。走るまでは、書いた値のまま読める。
    written: Option<[u32; 2]>,
}

impl Default for Seen {
    fn default() -> Seen {
        Seen { number: NO_CALL, original: 0, direction: None, stepping: false, rewound: None, held: 0, reserved: [0; 8], written: None }
    }
}

impl Seen {
    /// 進められる命令の数。一命令ごとに止まるなら 1。走れば、書いた FPSR と FPCR は CPU のものになる。
    pub(super) fn budget(&mut self, left: u64) -> u64 {
        self.written = None;
        if self.stepping { left.min(1) } else { left }
    }

    /// 一命令ごとに止まるか。
    pub(super) const fn stepping(&self) -> bool {
        self.stepping
    }

    /// 呼び出しでない例外でカーネルに入った。
    pub(super) const fn excepted(&mut self) {
        self.number = NO_CALL;
    }

    /// `svc` でカーネルに入った。
    pub(super) const fn called(&mut self, number: u32, x0: u64) {
        self.number = number;
        self.original = x0;
    }
}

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
            *slot = match self.trace.direction {
                Some(direction) if number == DIRECTION_REGISTER => direction,
                Some(_) | None => self.read(number),
            };
        }
        for (at, value) in [(STACK, self.cpu.sp), (POINTER, self.cpu.pc), (PSTATE, self.cpu.nzcv.register() | self.trace.held)] {
            if let Some(slot) = words.get_mut(at) {
                *slot = value;
            }
        }
        words
    }

    /// `struct user_fpsimd_state` の像。
    fn simd(&self) -> Vec<u8> {
        // (FPSR と FPCR の書いて残るビットは、下の 32 ビットに収まる)
        let held = [self.cpu.status.register(), self.cpu.control.register()].map(sake_cpu::alu::low32);
        let words = self.trace.written.absent(Absent::Unset, held);
        let vectors = (0..32).flat_map(|number| self.cpu.vector(Vreg::new(number)).to_le_bytes());
        vectors.chain(words.into_iter().flat_map(u32::to_le_bytes)).chain(self.trace.reserved).collect()
    }

    fn set_simd(&mut self, bytes: &[u8; SIMD_BYTES]) {
        let (vectors, rest) = bytes.split_at(512);
        for (number, sixteen) in (0..32).zip(vectors.as_chunks::<16>().0) {
            self.cpu.set_vector(Vreg::new(number), u128::from_le_bytes(*sixteen));
        }
        let (words, reserved) = rest.split_at(8);
        let mut written = [0; 2];
        for (slot, four) in written.iter_mut().zip(words.as_chunks::<4>().0) {
            *slot = u32::from_le_bytes(*four);
        }
        for (slot, byte) in self.trace.reserved.iter_mut().zip(reserved) {
            *slot = *byte;
        }
        let [status, control] = written;
        self.cpu.status = Status::from_register(status.into());
        self.cpu.control = Control::from_register(control.into());
        self.trace.written = Some(written);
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
        })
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
            // (停止の向きを見せているレジスタへの書き込みは捨てる)
            if number != DIRECTION_REGISTER || self.trace.direction.is_none() {
                self.write(number, value);
            }
        }
        self.cpu.sp = stack;
        self.cpu.pc = pointer;
        self.cpu.nzcv = Nzcv::from_register(pstate);
        self.trace.held = pstate & !(CONDITIONS | SINGLE_STEP);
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
            Regset::General | Regset::Extended | Regset::Unmeasured => None,
        }
    }

    fn set_image(&mut self, set: Regset, bytes: &[u8]) -> Option<Result<(), Errno>> {
        match set {
            Regset::Float => {
                self.set_simd(<&[u8; SIMD_BYTES]>::try_from(bytes).ok()?);
            }
            Regset::ThreadLocal => self.cpu.tpidr = u64::from_le_bytes(*bytes.first_chunk::<8>()?),
            Regset::CallNumber => self.trace.number = u32::from_le_bytes(*bytes.first_chunk::<4>()?),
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
        self.trace.stepping = next.is_some();
    }

    fn halting(&mut self, stop: Stop) {
        self.trace.direction = match stop {
            Stop::Entry => Some(0),
            Stop::Exit => Some(1),
            Stop::Signal(..) | Stop::Group(_) | Stop::Event(_) | Stop::Happened(..) => None,
        };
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
            self.trace.rewound = Some(Rewound { kind, restart });
        }
        self.trace.number = NO_CALL;
    }

    fn stepped_call(&self, _: u32, _: Global) -> Cause {
        // (一般の `user_single_step_report` は、SI_USER で送り主 0 の SIGTRAP を送る)
        Cause::Sent { process: 0, user: Global::new(0) }
    }

    fn interrupted(&self) -> Option<Interrupted> {
        self.trace.rewound.map(|rewound| rewound.kind)
    }

    fn call_again(&mut self) {
        // (呼び出しの命令には、止まる前に戻した)
        self.trace.rewound = None;
    }

    fn call_rest(&mut self) {
        if self.pending_restart().is_some() {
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
