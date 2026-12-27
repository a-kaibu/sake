//! ゲストの関数を呼ぶ (再入): 関数の処理の途中でゲストの手続き (WndProc・TIMERPROC) を呼び、
//! 返ったら続き ([`Then`]) を処理する。
//!
//! 呼ぶとき、境界で止まったスレッドのスタック (ESP は関数の戻り先を指す) の下へ、引数の
//! 枠 ([`Arg::Frame`])、中身 ([`Arg::Block`])、引数、戻り先 (境界の入口 [`CALLBACK_RETURN`]) を積む。手続きが
//! 戻ってきたら、Windows と同じく ESP を積む前の値へ戻し (手続きの呼び出し規約の誤りを
//! 持ち越さない)、EAX を手続きの結果として続きへ渡す。続きはまた手続きを呼んでもよく、
//! 最後に元の関数の結果を返す。呼び出しはスレッドごとに入れ子にでき、内側から順に戻る。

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

/// 手続きから戻ってくる境界の入口の番号 (`GateTarget::CallbackReturn`)。
pub const CALLBACK_RETURN: usize = 1;

/// 手続きの引数。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Arg {
    /// 値。
    #[save(1)]
    Value(#[save(1)] u32),
    /// 番地と同じ幅の値。32 ビットの手続きには下の 32 ビットを渡す。
    #[save(2)]
    Pointer(#[save(1)] u64),
    /// スタックに置く中身。引数はそのアドレス。
    #[save(3)]
    Block(#[save(1)] Vec<u8>),
    /// スタックに置く中身で、`pointer` バイト目の語に中身の `target` バイト目のアドレスを入れる
    /// (NCCALCSIZE_PARAMS の lppos のように、中身の中の別の構造を指す)。引数はそのアドレス。
    #[save(4)]
    Linked {
        /// 中身。
        #[save(1)]
        bytes: Vec<u8>,
        /// アドレスを入れる語の位置。
        #[save(2)]
        pointer: usize,
        /// 指す先の位置。
        #[save(3)]
        target: usize,
    },
    /// 呼ぶ関数の自分の枠のバイト数。引数ではなく、手続きに入ったときのスタックポインタをその分だけ下げる
    /// (書かずに残した所を読む手続きがあるので、深さが手続きの結果を変える)。
    #[save(5)]
    Frame(#[save(1)] u32),
    /// 引数ではなく、手続きに入ったときのスタックポインタから `far` バイト下と `near` バイト下の間を 0 で埋める (手続きの前に関数がそこを使って
    /// 残した 0)。
    #[save(6)]
    Cleared {
        /// 遠い端までの距離。
        #[save(1)]
        far: u32,
        /// 近い端までの距離。
        #[save(2)]
        near: u32,
    },
    /// 番地の幅の符号つきの値 (LPARAM)。x64 の手続きへは符号を広げて渡し、その手続きの答え (LRESULT) が 32 ビットに収まるか確かめる。
    #[save(7)]
    Signed(#[save(1)] u32),
}

/// 手続きが戻った後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Then {
    /// 手続きの結果を関数の結果にする。
    #[save(1)]
    Result,
    /// 手続きの結果に関わらず、この値を関数の結果にする。
    #[save(2)]
    Value(#[save(1)] u32),
    /// UnhandledExceptionFilter の呼んだ未処理の例外の関数の答え ([`crate::win::kernel32::exception`])。
    #[save(3)]
    Unhandled,
    /// 同じ手続きへの決まった呼び出しの列の続き ([`crate::win::series`])。
    #[save(5)]
    Calls(#[save(1)] Box<crate::win::series::Calls>),
    /// ゲストのオブジェクトの方法の決まった呼び出しの列の続き ([`crate::win::series`])。
    #[save(6)]
    Methods(#[save(1)] Box<crate::win::series::Methods>),
    /// DLL の書いた続き ([`crate::win::leaf::call`])。
    #[save(7)]
    Leaf(#[save(1)] crate::win::leaf::Resume),
    /// [`Then::Leaf`] と同じだが、手続きは float を ST(0) で返し、続きにはその単精度のビットを結果として渡す。
    #[save(24)]
    LeafSingle(#[save(1)] crate::win::leaf::Resume),
    /// 葉の DLL の裏のスレッドの手続きの続き ([`crate::win::leaf::Hooks::serve`])。
    #[save(8)]
    Service,
    /// SetErrorInfo・GetErrorInfo が情報の関数を呼んだ続き ([`crate::win::leaf::OleSteps`])。
    #[save(12)]
    ErrorInfo(#[save(1)] crate::win::ole32::errinfo::Step),
    /// クラスのオブジェクトの関数を呼んだ続き ([`crate::win::leaf::OleSteps`])。
    #[save(23)]
    ClassObject(#[save(1)] crate::win::ole32::classobj::Step),
    /// CoMarshalInterface と取り出しがオブジェクトの関数を呼んだ続き ([`crate::win::leaf::OleSteps`])。
    #[save(25)]
    Marshal(#[save(1)] Box<crate::win::ole32::marshal::Step>),
    /// 積まれた手続き (APC) の続き (次の手続きか、呼び終えた後の答え)。
    #[save(21)]
    Apcs(#[save(1)] crate::win::kernel32::apc::Delivered),
    /// CopyFileEx の進みの手続きの戻り ([`crate::win::kernel32::copyex`])。
    #[save(22)]
    CopyProgress(#[save(1)] Box<crate::win::kernel32::copyex::Job>),
    /// DLL の初期化の関数と TLS の関数 ([`Windows::notices`]) の、`next` 番目からを呼ぶ。
    #[save(18)]
    Notify {
        /// 関数に渡す理由。
        #[save(1)]
        reason: crate::win::TlsReason,
        /// 次に呼ぶ関数の番号。
        #[save(2)]
        next: u32,
        /// 呼び終えた後。
        #[save(3)]
        after: After,
    },
    /// 実行中に読み込むか放すゲストの DLL の DllMain の戻り ([`crate::win::kernel32::dynamic`])。
    #[save(19)]
    Library,
    /// FLS の後始末の関数を順に呼ぶ ([`crate::win::kernel32::fls`])。
    #[save(20)]
    Fls {
        /// 残りの関数と値。
        #[save(1)]
        pending: Vec<FlsCleanup>,
        /// 呼び終えた後。
        #[save(2)]
        done: FlsDone,
    },
}

/// 続き一つの大きさの上限 (バイト)。手続きを呼ぶたびに続きを一つ積むので、一つの腕の欄が増えると全ての呼び出しの確保が増える
/// (今の最も大きいものに合わせる)。これより大きい続きは箱に入れる。
const THEN_BYTES: usize = 40;
const _: () = assert!(core::mem::size_of::<Then>() <= THEN_BYTES, "手続きが戻った後の続きが大きすぎる (大きい腕を箱に入れる)");

/// FLS の後始末の関数の呼び出し一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct FlsCleanup {
    /// 後始末の関数 (`FlsAlloc` に渡したもの)。
    #[save(1)]
    pub function: u32,
    /// 渡す値 (スレッドがその番号に置いた 0 でない値)。
    #[save(2)]
    pub value: u64,
}

/// FLS の後始末を呼び終えた後。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum FlsDone {
    /// 関数 (`FlsFree`) の結果としてこの値を返す。
    #[save(1)]
    Return(#[save(1)] u32),
    /// 眠っているファイバー (記録の番地) を消す続き (`DeleteFiber`)。
    #[save(2)]
    Fiber(#[save(1)] u32),
    /// スレッドかプロセスの終わりの続き。
    #[save(3)]
    End(#[save(1)] Ending),
}

/// スレッドかプロセスの終わり (FLS の後始末の後に DLL へ知らせて終える)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Ending {
    /// DLL_THREAD_DETACH を知らせてスレッドをこの終了コードで終える。
    #[save(1)]
    Thread(#[save(1)] u32),
    /// DLL_PROCESS_DETACH を知らせてプロセスをこの終了コードで終える。
    #[save(2)]
    Process(#[save(1)] u32),
}

/// 知らせ終えた後。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// スレッドの開始関数 (最初のスレッドなら実行ファイルの入口) へ移る。
    #[save(1)]
    Start,
    /// スレッド (DLL_THREAD_DETACH) かプロセス (DLL_PROCESS_DETACH) をこの終了コードで終わらせる。
    #[save(2)]
    Exit(#[save(1)] u32),
}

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

impl Then {
    /// 呼び返しの中の例外を、呼んだ関数が受け止めるか ([`crate::win::kernel32::seh`])。
    const fn guards(&self) -> bool {
        match self {
            Then::Calls(calls) => calls.guarded(),
            Then::Result
            | Then::Value(_)
            | Then::Unhandled
            | Then::Methods(_)
            | Then::Leaf(_)
            | Then::LeafSingle(_)
            | Then::Service
            | Then::ErrorInfo(_)
            | Then::ClassObject(_)
            | Then::Marshal(_)
            | Then::Apcs(_)
            | Then::CopyProgress(_)
            | Then::Notify { .. }
            | Then::Library
            | Then::Fls { .. } => false,
        }
    }
}

/// 呼び出し中の手続きの記録。
#[derive(Clone, Debug, Save)]
pub(super) struct Saved {
    #[save(1)]
    then: Then,
    /// 元の関数から戻るときの枠。
    #[save(2)]
    frame: Frame,
    /// 積む前の ESP。
    #[save(3)]
    esp: u32,
    /// [`Arg::Block`] を置いたアドレスと長さ (引数の順)。
    #[save(4)]
    blocks: Vec<(Va, usize)>,
    /// x64 の手続きへ渡した中身の形 (引数の順)。あれば `blocks` は x64 の形の場所と長さで、戻ったら 32 ビットの形にして続きへ渡す。
    #[save(5, absent = Vec::new())]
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
                Arg::Frame(bytes) => top = Va::new(below(Below { top: top.get(), bytes: *bytes })),
                Arg::Cleared { .. } => {}
                Arg::Block(bytes) | Arg::Linked { bytes, .. } => {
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
                Arg::Value(_) | Arg::Signed(_) | Arg::Pointer(_) | Arg::Frame(_) | Arg::Cleared { .. } => continue,
                Arg::Block(bytes) => (bytes.clone(), None),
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
        let popped = matches!(saved.then, Then::LeafSingle(_)).then(|| sake_cpu::exec::store_single(&mut entry.cpu));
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
        let reply = self.then(loans, env, thread, saved.then, (result, &contents))?;
        self.reply(env, thread, saved.frame, reply)
    }

    /// ole32 の続き ([`crate::win::leaf::Hooks::ole`])。
    ///
    /// # 契約
    /// - 拒む: 実行に ole32 を入れていなければ内部の不変条件の違反
    /// - 後: ole32 の葉の続き @test(sake::guests errinfo::the_default_host_matches_windows) @test(sake::guests cocls::the_default_host_matches_windows)
    fn ole_steps(&self) -> Result<crate::win::leaf::OleSteps, End> {
        self.core.leaves.get(Dll::Ole32).and_then(|leaf| leaf.hooks.ole).ok_or(state("ole32 の続きを受ける葉が無い"))
    }

    /// kernel32 の続き ([`crate::win::leaf::Hooks::kernel32`])。
    ///
    /// # 契約
    /// - 拒む: 実行に kernel32 の葉を入れていなければ内部の不変条件の違反
    /// - 後: kernel32 の葉の続き @test(sake::guests iocp::the_default_host_matches_windows) @test(sake::guests profile::the_default_host_matches_windows)
    pub(in crate::win) fn kernel32_steps(&self) -> Result<crate::win::leaf::Kernel32Steps, End> {
        self.core.leaves.get(Dll::Kernel32).and_then(|leaf| leaf.hooks.kernel32).ok_or(state("kernel32 の続きを受ける葉が無い"))
    }

    /// 手続きが結果と読み戻した中身 `returned` で戻った後の続き `then`。
    fn then(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, then: Then, returned: (u32, &[Vec<u8>])) -> Result<Reply, End> {
        let at = At { thread, eip: self.cpu(thread).ok_or(state("続きを受けるスレッドが無い"))?.eip };
        let (result, contents) = returned;
        match then {
            Then::Result => Ok(Reply::Return(result)),
            Then::Unhandled => Ok(Reply::Return(kernel32::exception::unhandled(result))),
            Then::Apcs(delivered) => (self.kernel32_steps()?.delivered)(&mut Ctx::new(self, env, at), delivered),
            Then::CopyProgress(job) => (self.kernel32_steps()?.copied)(&mut Ctx::new(self, env, at), *job, result),
            Then::Value(value) => Ok(Reply::Return(value)),
            Then::Calls(calls) => calls.returned(&mut Ctx::<kernel32::Kernel32>::new(self, env, at), result),
            Then::Methods(methods) => methods.next(&mut Ctx::<kernel32::Kernel32>::new(self, env, at)),
            Then::Leaf(resume) | Then::LeafSingle(resume) => resume.run(loans, (self, env), at, returned),
            Then::Service => self.serve(loans, env, thread),
            Then::ErrorInfo(step) => (self.ole_steps()?.error_info)(&mut Ctx::new(self, env, at), step, result),
            Then::ClassObject(step) => (self.ole_steps()?.class_object)(&mut Ctx::new(self, env, at), step, result, contents),
            Then::Marshal(step) => (self.ole_steps()?.marshal)(&mut Ctx::new(self, env, at), *step, result, contents),
            Then::Notify { reason, next, after } => self.notified(loans, env, thread, (reason, next, after), result),
            Then::Library => kernel32::dynamic::returned(&mut Ctx::new(self, env, at), result),
            Then::Fls { pending, done } => kernel32::fls::returned(loans, (self, env), thread, pending, done),
        }
    }
}
