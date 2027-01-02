//! ゲストの関数を呼ぶ (再入): 関数の処理の途中でゲストの手続き (WndProc・TIMERPROC) を呼び、
//! 返ったら続き ([`Then`]) を処理する。
//!
//! 呼ぶとき、境界で止まったスレッドのスタック (ESP は関数の戻り先を指す) の下へ、引数の
//! 枠 ([`Arg::Frame`])、中身 ([`Arg::Block`])、引数、戻り先 (境界の入口 [`CALLBACK_RETURN`]) を積む。手続きが
//! 戻ってきたら、Windows と同じく ESP を積む前の値へ戻し (手続きの呼び出し規約の誤りを
//! 持ち越さない)、EAX を手続きの結果として続きへ渡す。続きはまた手続きを呼んでもよく、
//! 最後に元の関数の結果を返す。呼び出しはスレッドごとに入れ子にでき、内側から順に戻る。

mod arg;
mod steps;

pub use arg::{Arg, Args};

use sake_kernel32_core::exception::trap;
use sake_kernel32_core::exception::guard::guard_at;
use sake_save::Save;
use sake_win64::types::Kind;
use crate::win::leaf::Loans;
use crate::end::Violation;
use crate::win::abi::{self, Guest};
use crate::win::api::{At, Dll};
use crate::win::ctx::Ctx;
use super::*;

mod ending;
mod enter;

use enter::Held;

pub use ending::{After, Ending};
mod then;
pub use then::{Observed, Then};
use then::THEN_BYTES;

/// DLL `module` の export しない入口 `name` を `args` で呼び、戻ったら `then` の続きをする。
///
/// # 契約
/// - 拒む: 入口を呼べなければ `End`
/// - 後: 入口の呼び出し @test(sake::guests d3d8full::the_default_host_matches_windows) @test(sake::guests dxgiscreen::the_default_host_matches_windows)
pub fn call_entry<D: crate::win::ctx::DllState>(ctx: &mut Ctx<'_, '_, D>, module: Dll, name: &'static str, args: Vec<u32>, then: Then) -> Result<super::Reply, End> {
    let target = ctx.entry_address(module, name)?;
    Ok(super::Reply::Call(Callback { target, args: args.into_iter().map(Arg::Value).collect(), then }))
}

/// 手続きから戻ってくる境界の入口の番号 (`GateTarget::CallbackReturn`)。
pub const CALLBACK_RETURN: usize = 1;

const _: () = assert!(core::mem::size_of::<Then>() <= THEN_BYTES, "手続きが戻った後の続きが大きすぎる (大きい腕を箱に入れる)");

/// ゲストの関数の呼び出し。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Callback {
    /// 呼ぶ関数 (stdcall)。
    pub target: u32,
    /// 引数 (左から)。
    pub args: Args,
    /// 戻った後の続き。
    pub then: Then,
}

/// 呼び出し中の手続きの記録。
#[derive(Clone, Debug, Save)]
pub struct Saved {
    then: Then,
    /// 元の関数から戻るときの枠。
    frame: Frame,
    /// 積む前の ESP。
    esp: u32,
    /// [`Arg::Block`] を置いたアドレスと長さ (引数の順)。
    blocks: Vec<(Va, usize)>,
    /// x64 の手続きへ渡した中身の形 (引数の順)。あれば `blocks` は x64 の形の場所と長さで、戻ったら 32 ビットの形にして続きへ渡す。
    shapes: Vec<Kind>,
    /// この呼び出しが手続きの前の見張り ([`Then::Observed`]) なら、戻った後に呼ぶ手続き。
    held: Option<Box<Held>>,
}

impl Windows {
    /// 関数の処理の結果を反映する。`frame` は元の関数から戻るときの枠。
    pub(super) fn reply(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, reply: Reply) -> Result<(), End> {
        self.deliver_packets(env)?;
        match reply {
            Reply::Return(value) => self.resume(env, thread, frame, value),
            Reply::Return64(value) => self.resume64(env, thread, frame, value),
            Reply::ReturnSingle(bits) => self.resume_single(env, thread, frame, bits),
            Reply::Block(pending) => {
                if pending.leaves_port() && !self.own.kernel32.ports.idle() {
                    super::kernel32::ports::blocks(&mut self.own.kernel32, self.core.process, env, thread)?;
                }
                self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.pending = Some((pending, frame));
                Ok(())
            }
            Reply::Ended => Ok(()),
            Reply::Raise(exception) => self.raise(env, thread, exception),
            Reply::Call(callback) => self.call_guest(env, thread, frame, callback),
            Reply::Seh(request) => self.seh(env, thread, frame, request),
            Reply::Fiber(record) => self.switch_fiber(env, thread, frame, record),
        }
    }

    /// ゲストの手続きが境界の入口 [`CALLBACK_RETURN`] へ戻ってきた。
    pub(super) fn callback_returned(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
        let entry = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
        let Some(saved) = entry.callbacks.pop() else {
            // 呼んでいない所へ戻ってきた。そこに命令は無い。
            let eip = entry.cpu.eip;
            return self.raise(env, thread, violation(eip, Violation { addr: eip, access: Touch::Execute }));
        };
        let eax = entry.cpu.reg(Reg::Eax);
        entry.cpu.set_reg(Reg::Esp, saved.esp);
        if saved.then.guards() {
            self.guard_leave(env, thread, guard_at(saved.esp))?;
        }
        let entry = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
        let popped = matches!(saved.then, Then::LeafSingle(_) | Then::StepSingle(_)).then(|| sake_cpu::exec::store_single(&mut entry.cpu));
        let result = match popped {
            None => eax,
            Some(Ok(bits)) => bits,
            Some(Err(sake_cpu::exec::Exit::Trap(trap))) => {
                let (eip, mxcsr) = (entry.cpu.eip, entry.cpu.sse.mxcsr());
                return self.raise(env, thread, crate::run::exception(trap::Stopped { eip, trap, mxcsr })?);
            }
            Some(Err(sake_cpu::exec::Exit::Budget | sake_cpu::exec::Exit::Gate(_) | sake_cpu::exec::Exit::Fault(_) | sake_cpu::exec::Exit::Unsupported(_) | sake_cpu::exec::Exit::TimeStamp | sake_cpu::exec::Exit::LoadSegment(_))) => return Err(state("戻り値を取り出せない")),
        };
        let mut contents = Vec::new();
        for (at, len) in &saved.blocks {
            let mut bytes = vec![0; *len];
            let read = abi::read_into(self.core.process, env, *at, &mut bytes).or_fault()?;
            if read.is_err() {
                // 手続きがスタックを壊した。中身は手続きに渡したままとみなさず、例外にする。
                return self.raise(env, thread, violation(saved.frame.ret, Violation { addr: at.get(), access: Touch::Read }));
            }
            contents.push(bytes);
        }
        for (bytes, shape) in contents.iter_mut().zip(&saved.shapes) {
            *bytes = shape.narrowed(bytes).map_err(|_| state("x64 の手続きの残した中身の形"))?;
        }
        let reply = match self.take_from_guest(thread) {
            Some(long) => self.then_long(loans, env, thread, saved.then, (long, &contents))?,
            None => self.then(loans, env, thread, saved.then, (result, &contents))?,
        };
        match (saved.held, reply) {
            (Some(held), Reply::Return(_)) => self.enter_held(env, thread, (saved.frame, saved.esp), *held),
            (_, reply) => self.reply(env, thread, saved.frame, reply),
        }
    }

    /// 手続きが 32 ビットに収まらない答え `long` で戻った後の続き `then`。答えをそのまま呼んだ側へ渡せる続きだけを進める。
    fn then_long(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, then: Then, (long, contents): (u64, &[Vec<u8>])) -> Result<Reply, End> {
        let at = At { thread, eip: self.cpu(thread).ok_or(state("続きを受けるスレッドが無い"))?.eip };
        match then {
            Then::Result => Ok(Reply::Return64(long)),
            Then::Step(called) | Then::StepGuarded(called) => called.returned_long(loans, (self, env), at, (long, contents)),
            Then::Value(value) => Ok(Reply::Return(value)),
            Then::Fls { pending, ending } => kernel32::fls::returned(loans, (self, env), thread, pending, ending),
            Then::Methods(_)
            | Then::Leaf(_)
            | Then::LeafSingle(_)
            | Then::StepSingle(_)
            | Then::Service
            | Then::Apcs(_)
            | Then::Observed(_)
            | Then::Notify { .. } => Err(state("x64 の手続きの 32 ビットに収まらない答え")),
        }
    }

    /// 手続きが結果と読み戻した中身 `returned` で戻った後の続き `then`。
    fn then(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, then: Then, returned: (u32, &[Vec<u8>])) -> Result<Reply, End> {
        let at = At { thread, eip: self.cpu(thread).ok_or(state("続きを受けるスレッドが無い"))?.eip };
        let (result, _) = returned;
        match then {
            Then::Result => Ok(Reply::Return(result)),
            Then::Apcs(delivered) => (self.kernel32_steps()?.delivered)(&mut Ctx::new(self, env, at), delivered),
            Then::Value(value) => Ok(Reply::Return(value)),
            Then::Methods(methods) => methods.next(&mut Ctx::<kernel32::Kernel32>::new(self, env, at)),
            Then::Leaf(resume) | Then::LeafSingle(resume) => resume.run(loans, (self, env), at, returned),
            Then::Step(called) | Then::StepSingle(called) | Then::StepGuarded(called) => called.returned(loans, (self, env), at, returned),
            Then::Service => self.serve(loans, env, thread),
            Then::Observed(_) => Err(state("見張りは手続きを呼ぶときに解く")),
            Then::Notify { reason, next, after } => self.notified(loans, env, thread, (reason, next, after), result),
            Then::Fls { pending, ending } => kernel32::fls::returned(loans, (self, env), thread, pending, ending),
        }
    }
}

impl ThreadState {
    /// 例外を受け止める登録 `reg` を積んだ呼び出しと、その内側の呼び出しを捨てる。戻り値はその関数の戻り方。
    /// その呼び出しが無ければ (ゲストが登録を作った) 何も捨てない。
    pub(super) fn abandon_guarded(&mut self, reg: u32) -> Option<Frame> {
        let index = self.callbacks.iter().rposition(|saved| saved.then.guards() && guard_at(saved.esp) == reg)?;
        let found = self.callbacks.get(index).map(|saved| (saved.frame, saved.esp));
        self.callbacks.truncate(index);
        let (frame, esp) = found?;
        self.cpu.set_reg(Reg::Esp, esp);
        Some(frame)
    }
}
