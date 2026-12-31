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

pub use arg::Arg;

use sake_kernel32_core::counts::Since;
use sake_kernel32_core::memory::regions::At as Displaced;
use sake_kernel32_core::boundary::{Below, Entry, below, entry_below, fixed_gate, padded};
use sake_save::Save;
use sake_win64::types::Kind;
use sake_num::{Absent, Clamped, OrAbsent as _};
use crate::win::leaf::Loans;
use crate::end::Violation;
use crate::win::abi::{self, Guest};
use crate::win::api::{At, Dll};
use crate::win::ctx::Ctx;
use super::*;

mod ending;

pub use ending::{After, Ending, FlsCleanup, FlsDone};
mod then;
pub use then::Then;
use then::THEN_BYTES;

/// 手続きから戻ってくる境界の入口の番号 (`GateTarget::CallbackReturn`)。
pub const CALLBACK_RETURN: usize = 1;

const _: () = assert!(core::mem::size_of::<Then>() <= THEN_BYTES, "手続きが戻った後の続きが大きすぎる (大きい腕を箱に入れる)");

/// ゲストの関数の呼び出し。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Callback {
    /// 呼ぶ関数 (stdcall)。
    pub target: u32,
    /// 引数 (左から)。
    pub args: Vec<Arg>,
    /// 戻った後の続き。
    pub then: Then,
}

/// 呼び出し中の手続きの記録。
#[derive(Clone, Debug, Save)]
pub(super) struct Saved {
    then: Then,
    /// 元の関数から戻るときの枠。
    frame: Frame,
    /// 積む前の ESP。
    esp: u32,
    /// [`Arg::Block`] を置いたアドレスと長さ (引数の順)。
    blocks: Vec<(Va, usize)>,
    /// x64 の手続きへ渡した中身の形 (引数の順)。あれば `blocks` は x64 の形の場所と長さで、戻ったら 32 ビットの形にして続きへ渡す。
    shapes: Vec<Kind>,
}

/// ゲストの関数を呼ぶ枠をスタックへ書く: 引数の中身を置き、`entry` に戻り先、その上に値を順に書く。
/// (閉包の中で `?` を続けて書くと Flux が止まるので、名前のある関数にする。)
#[flux_rs::spec(fn(&mut abi::Batch, &[(Va, Vec<u8>)], Va, u32, &[u32]) -> Result<(), MemFault>)]
fn push_frame(mem: &mut abi::Batch<'_, '_>, placed: &[(Va, Vec<u8>)], entry: Va, return_gate: u32, values: &[u32]) -> Result<(), MemFault> {
    for (at, bytes) in placed {
        mem.write(*at, bytes)?;
    }
    mem.write_u32(entry, return_gate)?;
    let mut at = entry;
    for value in values {
        at = at.wrapping_add(4);
        mem.write_u32(at, *value)?;
    }
    Ok(())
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

    /// ゲストの関数を呼ぶ。
    fn call_guest(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, callback: Callback) -> Result<(), End> {
        let cpu = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        let esp = cpu.reg(Reg::Esp);
        if self.wide_code(callback.target) {
            let crate::win::win64::Placed { blocks, shapes } = match self.enter_wide(env, thread, callback.target, &callback.args)? {
                Ok(placed) => placed,
                Err(fault) => return self.raise(env, thread, access_violation(cpu.eip, fault)),
            };
            let entry = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
            entry.callbacks.push(Saved { then: callback.then, frame, esp, blocks, shapes });
            env.kernel.continue_thread(thread)?;
            return Ok(());
        }
        let guard = callback.then.guards().then(|| crate::win::kernel32::seh::guard_at(esp));
        let mut top = Va::new(guard.absent(Absent::Omitted, esp));
        let mut blocks = Vec::new();
        let mut values = Vec::new();
        for arg in &callback.args {
            match arg {
                Arg::Value(value) | Arg::Signed(value) => values.push(*value),
                Arg::Pointer(value) => values.push(crate::win::ticks::return_words_64(*value).0),
                Arg::Double(value) => {
                    let (low, high) = crate::win::ticks::return_words_64(*value);
                    values.extend([low, high]);
                }
                Arg::Exact(value) => values.push(sake_win64::message::narrow(*value).map_err(|_| state("32 ビットの手続きへ渡せない 64 ビットの値"))?),
                Arg::Shaped { narrow: None, .. } => return Err(state("32 ビットの手続きへ渡せない形の中身")),
                Arg::Frame(bytes) => top = Va::new(below(Below { top: top.get(), bytes: *bytes })),
                Arg::Cleared { .. } => {}
                Arg::Block(bytes) | Arg::Record(bytes) | Arg::Linked { bytes, .. } | Arg::Shaped { narrow: Some(bytes), .. } => {
                    top = Va::new(below(Below { top: top.get(), bytes: padded(bytes.len()).ok_or(state("引数の中身が大きすぎる"))? }));
                    blocks.push((top, bytes.len()));
                    values.push(top.get());
                }
            }
        }
        let mut placed = Vec::new();
        let mut block_at = blocks.iter();
        for arg in &callback.args {
            let (bytes, link) = match arg {
                Arg::Value(_) | Arg::Signed(_) | Arg::Pointer(_) | Arg::Double(_) | Arg::Exact(_) | Arg::Shaped { narrow: None, .. } | Arg::Frame(_) | Arg::Cleared { .. } => continue,
                Arg::Block(bytes) | Arg::Record(bytes) | Arg::Shaped { narrow: Some(bytes), .. } => (bytes.clone(), None),
                Arg::Linked { bytes, pointer, target } => (bytes.clone(), Some((*pointer, *target))),
            };
            let (at, _) = *block_at.next().ok_or(state("引数の中身の置き場所"))?;
            let mut bytes = bytes;
            if let Some((pointer, target)) = link {
                let offset = u32::try_from(target).map_err(|_| state("引数の中身の中の位置"))?;
                *bytes.get_mut(pointer..).and_then(<[u8]>::first_chunk_mut::<4>).ok_or(state("引数の中身の中の位置"))? = Displaced { base: at.get(), offset }.address().to_le_bytes();
            }
            placed.push((at, bytes));
        }
        let return_gate = fixed_gate(u32::clamped(CALLBACK_RETURN));
        let count = u32::try_from(values.len()).map_err(|_| state("引数の数"))?;
        let entry = Va::new(entry_below(Entry { top: top.get(), words: count }));
        for arg in &callback.args {
            if let Arg::Cleared { far, near } = arg {
                let len = usize::try_from(Since { from: u64::from(*near), to: u64::from(*far) }.passed()).map_err(|_| state("消す所の長さ"))?;
                placed.push((Va::new(below(Below { top: entry.get(), bytes: *far })), vec![0; len]));
            }
        }
        if let Some(reg) = guard {
            let handler = self.gate_address(GateTarget::GuardHandler).ok_or(End::Unsupported(Unsupported::TooManyImports))?;
            let next = self.exception_list(env, thread)?;
            placed.push((Va::new(reg), crate::guest::le_bytes(&[next, handler])));
        }
        let written = abi::batch(self.core.process, env, |mem| push_frame(mem, &placed, entry, return_gate, &values))?;
        if let Err(fault) = written {
            return self.raise(env, thread, access_violation(cpu.eip, fault));
        }
        let entry_state = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
        entry_state.callbacks.push(Saved { then: callback.then, frame, esp, blocks, shapes: Vec::new() });
        entry_state.cpu.set_reg(Reg::Esp, entry.get());
        entry_state.cpu.eip = callback.target;
        if let Some(reg) = guard {
            self.set_exception_list(env, thread, reg)?;
        }
        env.kernel.continue_thread(thread)?;
        Ok(())
    }

    /// 例外を受け止める登録 `reg` を積んだ呼び出しと、その内側の呼び出しを捨てる。戻り値はその関数の戻り方。
    /// その呼び出しが無ければ (ゲストが登録を作った) 何も捨てない。
    pub(super) fn abandon_guarded(&mut self, thread: ThreadId, reg: u32) -> Result<Option<Frame>, End> {
        let entry = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
        let found = entry.callbacks.iter().rposition(|saved| saved.then.guards() && crate::win::kernel32::seh::guard_at(saved.esp) == reg);
        let Some(index) = found else { return Ok(None) };
        let frame = entry.callbacks.get(index).map(|saved| (saved.frame, saved.esp));
        entry.callbacks.truncate(index);
        let Some((frame, esp)) = frame else { return Ok(None) };
        entry.cpu.set_reg(Reg::Esp, esp);
        Ok(Some(frame))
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
            self.guard_leave(env, thread, crate::win::kernel32::seh::guard_at(saved.esp))?;
        }
        let entry = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
        let popped = matches!(saved.then, Then::LeafSingle(_) | Then::StepSingle(_)).then(|| sake_cpu::exec::store_single(&mut entry.cpu));
        let result = match popped {
            None => eax,
            Some(Ok(bits)) => bits,
            Some(Err(sake_cpu::exec::Exit::Trap(trap))) => {
                let (eip, mxcsr) = (entry.cpu.eip, entry.cpu.sse.mxcsr());
                return self.raise(env, thread, crate::run::exception(eip, trap, mxcsr)?);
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
        self.reply(env, thread, saved.frame, reply)
    }

    /// 手続きが 32 ビットに収まらない答え `long` で戻った後の続き `then`。答えをそのまま呼んだ側へ渡せる続きだけを進める。
    fn then_long(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, then: Then, (long, contents): (u64, &[Vec<u8>])) -> Result<Reply, End> {
        let at = At { thread, eip: self.cpu(thread).ok_or(state("続きを受けるスレッドが無い"))?.eip };
        match then {
            Then::Result => Ok(Reply::Return64(long)),
            Then::Step(called) => called.returned_long(loans, (self, env), at, (long, contents)),
            Then::Value(value) => Ok(Reply::Return(value)),
            Then::Unhandled
            | Then::Calls(_)
            | Then::Methods(_)
            | Then::Leaf(_)
            | Then::LeafSingle(_)
            | Then::StepSingle(_)
            | Then::Service
            | Then::Apcs(_)
            | Then::CopyProgress(_)
            | Then::Notify { .. }
            | Then::Library
            | Then::Fls { .. } => Err(state("x64 の手続きの 32 ビットに収まらない答え")),
        }
    }

    /// 手続きが結果と読み戻した中身 `returned` で戻った後の続き `then`。
    fn then(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, then: Then, returned: (u32, &[Vec<u8>])) -> Result<Reply, End> {
        let at = At { thread, eip: self.cpu(thread).ok_or(state("続きを受けるスレッドが無い"))?.eip };
        let (result, _) = returned;
        match then {
            Then::Result => Ok(Reply::Return(result)),
            Then::Unhandled => Ok(Reply::Return(kernel32::exception::unhandled(result))),
            Then::Apcs(delivered) => (self.kernel32_steps()?.delivered)(&mut Ctx::new(self, env, at), delivered),
            Then::CopyProgress(job) => (self.kernel32_steps()?.copied)(&mut Ctx::new(self, env, at), *job, result),
            Then::Value(value) => Ok(Reply::Return(value)),
            Then::Calls(calls) => calls.returned(&mut Ctx::<kernel32::Kernel32>::new(self, env, at), result),
            Then::Methods(methods) => methods.next(&mut Ctx::<kernel32::Kernel32>::new(self, env, at)),
            Then::Leaf(resume) | Then::LeafSingle(resume) => resume.run(loans, (self, env), at, returned),
            Then::Step(called) | Then::StepSingle(called) => called.returned(loans, (self, env), at, returned),
            Then::Service => self.serve(loans, env, thread),
            Then::Notify { reason, next, after } => self.notified(loans, env, thread, (reason, next, after), result),
            Then::Library => kernel32::dynamic::returned(&mut Ctx::new(self, env, at), result),
            Then::Fls { pending, done } => kernel32::fls::returned(loans, (self, env), thread, pending, done),
        }
    }
}
