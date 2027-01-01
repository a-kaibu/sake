//! 届いたシグナルを配る: 既定の動きをするか、ハンドラのスタックの形を置いて呼ぶ。`sigreturn` で戻す。

use sake_files::store::Store;
use sake_files::Files;
use sake_guestmem::region::Region;
use sake_mac_core::handling::{self, DEFAULT, IGNORE, Number, deliver::{Handled, Next}, frame::{self, Info, Interrupted, Registers, Saved, Trapped}};
use sake_mac_core::signal::Sent;
use sake_num::{Absent, OrAbsent as _};
use kome::Access;
use sake_x64::inst::Trap;
use sake_x64::{Reg, context};

use super::load::ORDER;
use super::{Process, Spaces};
use crate::calls::Spread;
use crate::end::{Case, End, Signal, Unsupported};

/// RFLAGS の、利用者が変えられる CF・PF・AF・ZF・SF・TF・DF・OF。
const USER_FLAGS: u64 = 0xDD5;
/// 方向フラグ。
const DIRECTION: u64 = 0x400;

/// 例外で届くシグナルの中身。
#[derive(Clone, Copy, Debug)]
pub(super) struct Exception {
    /// 番号。
    pub number: u8,
    /// `si_code`。
    pub code: u32,
    /// `si_addr`。
    pub address: u64,
    /// `mcontext` の `es`。
    pub trap: Trapped,
}

impl Process {
    /// 呼び出しで他のスレッドにも及んだ変更を行い、今のスレッドに届いているものを配る。
    pub(super) fn deliver<R: Region, S: Store>(&mut self, spaces: &mut Spaces<R>, files: &mut Files<S>) -> Result<Option<End>, End> {
        match self.signals.spread.take() {
            Some(Spread::Mask { how, set }) => self.turns.mask_others(how, set),
            Some(Spread::Forget(number)) => self.turns.forget_in_others(&self.signals.actions, number),
            Some(Spread::Send(number)) => {
                if let Some(end) = self.send(number)? {
                    return Ok(Some(end));
                }
            }
            None => {}
        }
        loop {
            match self.signals.thread.next(&mut self.signals.actions) {
                Next::Nothing => return Ok(None),
                Next::Default(Sent::Ends(signal)) => return Ok(Some(End::Signaled(signal))),
                Next::Default(_) => return Err(End::Unsupported(Unsupported::Use(37, Case::Signal))),
                Next::Handle(handled) => {
                    // (自分で送ったもの: `si_status` は番号、`si_addr` は割り込んだ RIP)
                    let number = u32::from(handled.number.get());
                    let info = Info { number, code: 0, pid: files.process().0, uid: files.identity().user, status: number, address: self.cpu.rip };
                    if let Some(end) = self.call_handler(spaces, files, handled, info, Trapped::default())? {
                        return Ok(Some(end));
                    }
                }
            }
        }
    }

    /// プロセスに届いた番号を渡すスレッドを決める。
    fn send(&mut self, number: Number) -> Result<Option<End>, End> {
        let action = self.signals.actions.action(number);
        match self.turns.receiver(number, &self.signals.thread) {
            None => self.signals.thread.post(&self.signals.actions, number),
            Some(other) => {
                // (読み取りを待つスレッドに届くと、やり直しを頼まないハンドラは呼び出しを EINTR で失敗させる。確かめていない)
                if (other.waits || other.sleeps()) && action.handler > IGNORE && action.flags & handling::RESTART == 0 {
                    return Err(End::Unsupported(Unsupported::Use(37, Case::Signal)));
                }
                other.signals.post(&self.signals.actions, number);
            }
        }
        Ok(None)
    }

    /// 例外 `exception` が起きた。ハンドラがあれば呼び、止めているか捨てる動作なら同じ命令を繰り返し、既定なら
    /// その番号で終わらせる。
    pub(super) fn exception<R: Region, S: Store>(&mut self, spaces: &mut Spaces<R>, files: &mut Files<S>, exception: Exception, default: Signal) -> Result<Option<End>, End> {
        let Some(number) = Number::new(exception.number.into()) else { return Ok(Some(End::Signaled(default))) };
        let action = self.signals.actions.action(number);
        let blocked = self.signals.thread.mask & number.bit() != 0;
        if action.handler == DEFAULT {
            return Ok(Some(End::Signaled(default)));
        }
        if action.handler == IGNORE || blocked {
            // (macOS は命令を繰り返し続ける。繰り返しも命令の数に入れる)
            self.steps = self.steps.saturating_add(1);
            return Ok(None);
        }
        self.signals.thread.post(&self.signals.actions, number);
        let Next::Handle(handled) = self.signals.thread.next(&mut self.signals.actions) else { return Err(crate::end::state("届いた例外が配られない")) };
        let info = Info { number: exception.number.into(), code: exception.code, pid: 0, uid: 0, status: 0, address: exception.address };
        self.call_handler(spaces, files, handled, info, exception.trap)
    }

    /// ハンドラのスタックの形を置き、ハンドラから始める。
    fn call_handler<R: Region, S: Store>(&mut self, spaces: &mut Spaces<R>, files: &mut Files<S>, handled: Handled, info: Info, trap: Trapped) -> Result<Option<End>, End> {
        let stack = self.signals.thread.stack;
        let switches = handled.switches(stack);
        let top = switches.then(|| stack.sp.wrapping_add(stack.size));
        let rsp = self.cpu.reg(Reg::Rsp);
        let at = frame::layout(rsp, top);
        let registers = Registers { general: ORDER.map(|reg| self.cpu.reg(reg)), rip: self.cpu.rip, flags: u32::from(&self.cpu.flags).into() };
        let interrupted = Interrupted { registers, float: context::saved(&self.cpu, true), trap };
        let saved = Saved {
            on_stack: stack.on,
            mask: handled.before,
            stack_size: if stack.disabled { 0 } else { stack.size },
            stack_flags: if stack.on { handling::STACK_ON } else { 0 },
        };
        let pieces: [(u64, &[u8]); 5] = [
            (at.entry, &self.signals.trampoline.to_le_bytes()),
            (at.base, &at.context.to_le_bytes()),
            (at.machine, &frame::machine(&interrupted)),
            (at.info, &frame::info(info)),
            (at.context, &frame::context(at, saved)),
        ];
        let mut memory = self.memory(spaces);
        for (address, bytes) in pieces {
            // (置けなければ、macOS は SIGILL で終わらせる)
            if memory.copy_out(files, address, bytes)? < bytes.len() {
                return Ok(Some(End::Signaled(Signal::IllegalInstruction)));
            }
        }
        self.signals.thread.stack.on = stack.on || switches;
        self.cpu.set_reg(Reg::Rdi, u64::from(handled.number.get()));
        self.cpu.set_reg(Reg::Rsi, at.info);
        self.cpu.set_reg(Reg::Rdx, at.context);
        self.cpu.set_reg(Reg::Rax, 0);
        self.cpu.set_reg(Reg::Rsp, at.entry);
        self.cpu.rip = handled.action.handler;
        self.cpu.flags = self.cpu.flags.with(sake_cpu::Masked { mask: sake_num::low_word(DIRECTION), value: 0 });
        Ok(None)
    }

    /// `sigreturn`: RDI の `ucontext` と、それが指す `mcontext` から、割り込んだ場所へ戻る。
    pub(super) fn sigreturn<R: Region, S: Store>(&mut self, spaces: &mut Spaces<R>, files: &mut Files<S>) -> Result<Option<End>, End> {
        let mut context = [0u8; 56];
        let mut machine = [0u8; 1032];
        let at = self.cpu.reg(Reg::Rdi);
        let mut memory = self.memory(spaces);
        let lost = Ok(Some(End::Signaled(Signal::Segmentation)));
        if memory.copy_in(files, at, &mut context)? < context.len() {
            return lost;
        }
        let from = u64::from_le_bytes(context.get(48..).and_then(|rest| rest.first_chunk::<8>()).copied().absent(Absent::PastEnd, [0; 8]));
        if memory.copy_in(files, from, &mut machine)? < machine.len() {
            return lost;
        }
        let (registers, float, saved) = frame::restored(&context, &machine);
        for (reg, value) in ORDER.into_iter().zip(registers.general) {
            self.cpu.set_reg(reg, value);
        }
        self.cpu.rip = registers.rip;
        self.cpu.flags = self.cpu.flags.with(sake_cpu::Masked { mask: sake_num::low_word(USER_FLAGS), value: sake_num::low_word(registers.flags & USER_FLAGS) });
        match context::restore(&mut self.cpu, &float, true) {
            Ok(()) => {}
            Err(_) => return lost,
        }
        self.signals.thread.mask = handling::blockable(saved.mask);
        self.signals.thread.stack.on = saved.on_stack;
        Ok(None)
    }
}

/// ページの例外 `signal` の中身。
pub(super) fn page(signal: Signal, at: u64, access: Access) -> Exception {
    // (利用者のコードの誤り 4、書き込み 2、命令の取り出し 16、ページがあって許されない 1)
    let kind: u32 = match access {
        Access::Read => 0,
        Access::Write => 2,
        Access::Execute => 16,
    };
    let present = u32::from(signal == Signal::Bus);
    let code = if signal == Signal::Bus { 2 } else { 1 };
    Exception { number: signal.number(), code, address: at, trap: Trapped { number: 14, code: 4 | kind | present, address: at } }
}

/// ハンドラで受けられる例外の中身と、ハンドラが無いときのシグナル。`rip` は例外の後の RIP。他の例外は確かめていない
/// ので `None`。
pub(super) const fn trap(trap: Trap, rip: u64) -> Option<(Exception, Signal)> {
    let (signal, code, vector) = match trap {
        Trap::DivideError(_) => (Signal::FloatingPoint, 7, 0),
        Trap::InvalidOpcode => (Signal::IllegalInstruction, 1, 6),
        Trap::Breakpoint | Trap::Interrupt(3) => (Signal::Trap, 1, 3),
        Trap::Privileged | Trap::TooLong | Trap::Protection | Trap::Stack | Trap::Interrupt(_) | Trap::SingleStep | Trap::Int1 | Trap::FloatError(_) | Trap::SimdError(_) => return None,
    };
    Some((Exception { number: signal.number(), code, address: rip, trap: Trapped { number: vector, code: 0, address: 0 } }, signal))
}
