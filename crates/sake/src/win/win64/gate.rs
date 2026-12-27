//! x64 の入口・例外で止まった後の処理と、32 ビットの関数の呼び出し。

use sake_save::Save;
use kome::{ProcessId, ThreadId};
use sake_isa::{Addr64, MemFault};
use sake_win64::message;
use sake_win64::call::{self, Arg, Copy};
use sake_win64::types::{Direction, Lost, function};
use sake_x64::exec::Exit;
use sake_x64::inst::Trap;
use sake_x64::{Cpu, Reg, XmmReg};

use crate::win::leaf::Loans;
use super::apis::Wide;
use super::threads::TEB64_LAST_ERROR;
use super::WideTask;
use crate::end::{End, Touch, Unsupported};
use crate::guest::Va;
use crate::win::api::{Api, Widths};
use crate::pe::{Import, Symbol};
use crate::win::env::abi::{self, Guest};
use crate::win::{Env, Frame, GateTarget, TEB_LAST_ERROR, Windows, access_violation, state, violation};

/// 整数の引数の載るレジスタ (前から順)。
const INTEGER_ARGS: [Reg; call::REGISTERS] = [Reg::Rcx, Reg::Rdx, Reg::R8, Reg::R9];

/// 呼び出し側が戻り先の上に空ける、レジスタの引数の置き場 (32 バイト) の次。5 番目からの引数がある。
const STACK_ARGS: u64 = 40;

/// 呼び合いの段。一つの段は、内側の関数が戻るまで外側の状態を持つ。
#[derive(Debug, Save)]
pub(super) enum Level {
    /// 32 ビットの関数の中。`esp` は呼ぶ前の 32 ビットのスタック。
    #[save(1)]
    Flat {
        /// 戻ったときの続き。
        #[save(1)]
        after: After,
        /// 呼ぶ前の 32 ビットのスタック。
        #[save(2)]
        esp: u32,
    },
    /// 32 ビットの関数が呼んだ x64 の手続きの中。戻るまで、外側の x64 のコードの止まった所を持つ。
    #[save(2)]
    Called {
        /// 止まった番地。
        #[save(1)]
        rip: u64,
        /// 止まったときのスタック。
        #[save(2)]
        rsp: u64,
        /// ウィンドウの手続きのように、答えが番地の幅の符号つきの値の呼び出しか。
        #[save(3, absent = false)]
        signed: bool,
    },
    /// 例外か終わり。x64 のコードへは戻らない。
    #[save(3)]
    Leaving,
    /// ベクタ化された例外のハンドラの中 ([`super::exception`])。
    #[save(4)]
    Vectored {
        /// 呼んでいる登録の番号。
        #[save(1)]
        number: u32,
        /// 渡した EXCEPTION_POINTERS の番地。
        #[save(2)]
        pointers: u64,
        /// 配っている例外。
        #[save(3)]
        exception: crate::end::Exception,
    },
}

/// 32 ビットの関数が戻ったときの続き。
#[derive(Debug, Save)]
pub(super) enum After {
    /// スレッドの初めの、32 ビットの仕事が済んだ。
    #[save(1)]
    Start {
        /// x64 の `(start, parameter)`。初めの仕事の中で呼ぶ x64 の DllMain がレジスタを使うので、走り始める前に置き直す。
        #[save(1, absent = None)]
        entry: Option<(Va, Va)>,
    },
    /// API が戻った。答えと写しを広げて返す。
    #[save(2)]
    Api {
        /// 関数。
        #[save(1)]
        wide: Box<Wide>,
        /// 写しと、その 32 ビットのスタックでの番地。
        #[save(2)]
        copies: Vec<(Copy, Va)>,
    },
    /// 両方の幅の引数を受ける関数が戻った。EDX:EAX を RAX にする。
    #[save(3)]
    Portable,
    /// 両方の幅の引数を受ける関数の行が戻った ([`portable_answer`] の値を RAX にする)。
    #[save(4)]
    PortableRow(#[save(1)] &'static Api),
}

/// 両方の幅の引数を受ける関数の行 `spec` が `returned` で戻ったときの RAX。32 ビットのプログラムも呼ぶ行は、型情報の表の答えの種類の通りに
/// 広げる (ハンドルと符号つきの整数は符号を広げる)。x64 だけの行と表に無い関数は、処理の関数が 64 ビットで答えた EDX:EAX。
///
/// # 契約
/// - 拒む: 答えが小数か形の変わる値を指す番地なら `None`
/// - 後: 上の通り @test(sake::win64 every_listed_function_is_called)
///
/// 篩型で絞らない: 値はどれでも (幅を広げるだけ)
fn portable_answer(spec: &Api, returned: call::Returned) -> Option<u64> {
    let listed = match spec.widths {
        Widths::Both => function(spec.module.name(), spec.name).and_then(|function| function.answer),
        Widths::Narrow | Widths::Wide => None,
    };
    match listed {
        Some(value) => call::answer(Some(value), returned),
        None => Some(call::joined(returned)),
    }
}

/// 関数 `api` の値が写せないときの、止まる理由。
///
/// # 契約
/// - 後: 関数の名前と理由 @test(sake::win64 what_does_not_fit_is_named)
///
/// 篩型で絞らない: 番地はどの値でも (写すだけ)
pub(super) const fn lost(api: &'static str, lost: Lost) -> End {
    End::Unsupported(Unsupported::Wide { api, lost })
}

/// 番地 `rip` の命令が触れる番地 `addr` を、イメージとスタックを置く 32 ビットの空間の番地にする。
///
/// # 契約
/// - 拒む: 4 GiB から先なら [`Unsupported::WideAddress`] @test(sake::win64 an_exception_in_x64_code_ends_the_process)
/// - 後: 同じ番地
///
/// 篩型で絞らない: 番地はどの値でも (収まらなければ断る)
pub(super) fn near(rip: u64, addr: u64) -> Result<u32, End> {
    u32::try_from(addr).map_err(|_| End::Unsupported(Unsupported::WideAddress { rip, addr }))
}

/// x64 の CPU の例外 `trap` を、同じ番号の例外になる 32 ビットの CPU の例外にする。
///
/// # 契約
/// - 後: #GP と #SS は番地の無いアクセス違反、他は同じ例外 @test(sake::win64 an_exception_in_x64_code_ends_the_process)
const fn narrow_trap(trap: Trap) -> sake_cpu::inst::Trap {
    use sake_cpu::inst::Trap as Narrow;
    match trap {
        Trap::DivideError(error) => Narrow::DivideError(error),
        Trap::InvalidOpcode => Narrow::InvalidOpcode,
        Trap::Privileged => Narrow::Privileged,
        Trap::TooLong | Trap::Protection | Trap::Stack => Narrow::Protection,
        Trap::SimdError(raised) => Narrow::SimdError(raised),
        Trap::FloatError(pending) => Narrow::FloatError(pending),
        Trap::Breakpoint => Narrow::Breakpoint,
        Trap::Interrupt(vector) => Narrow::Interrupt(vector),
        Trap::SingleStep => Narrow::SingleStep,
    }
}

impl Windows {
    /// スレッドの x64 の状態。
    ///
    /// # 契約
    /// - 拒む: x64 の形のスレッドでなければ `End`
    /// - 後: その状態 @test(sake::win64 every_listed_function_is_called)
    /// - 変える: self
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&mut Self, ThreadId) -> Result<&mut WideTask, End>)]
    pub(super) fn task_wide(&mut self, thread: ThreadId) -> Result<&mut WideTask, End> {
        self.win64.tasks.as_mut().and_then(|tasks| tasks.get_mut(&thread)).ok_or(state("x64 のスレッドの状態が無い"))
    }

    /// 実行した後の CPU の状態を書き戻す。
    #[flux_rs::spec(fn(&mut Self, ThreadId, Cpu) -> Result<(), End>)]
    pub(crate) fn set_task64(&mut self, thread: ThreadId, cpu: Cpu) -> Result<(), End> {
        self.task_wide(thread)?.cpu = cpu;
        Ok(())
    }

    /// スレッドが x64 のコードの中か。
    ///
    /// # 契約
    /// - 後: x64 のスレッドで、一番内側が x64 のコードなら真 @test(sake::guests x64vectored::the_default_host_matches_windows)
    pub(in crate::win) fn inside_wide(&mut self, thread: ThreadId) -> bool {
        self.task_wide(thread).is_ok_and(|task| task.inside())
    }

    /// スレッドが x64 のコードを離れる (例外を配るか、終わる)。x64 のコードの中でなければ何もしない。
    ///
    /// # 契約
    /// - 後: 以後のスレッドは 32 ビットの形で走る @test(sake::win64 an_exception_in_x64_code_ends_the_process)
    /// - 変える: self.win64
    #[flux_rs::spec(fn(&mut Self, ThreadId))]
    pub(in crate::win) fn leave_wide(&mut self, thread: ThreadId) {
        if let Some(task) = self.win64.tasks.as_mut().and_then(|tasks| tasks.get_mut(&thread)).filter(|task| task.inside()) {
            task.levels.push(Level::Leaving);
        }
    }

    /// x64 の命令の実行が `exit` で止まった。入口なら関数を呼び、例外なら配る。
    ///
    /// # 契約
    /// - 前: `thread` は x64 の形で走って止まったスレッド @caller
    /// - 拒む: 表に無い関数、写せない引数、扱わない命令、配れない例外なら `End`
    /// - 後: 関数の入口なら引数の幅を変えて 32 ビットの関数を呼ぶ。スレッドの戻り先なら EAX を終了コードにして終える。RDTSC なら kome の時刻を返す @test(sake::win64 every_listed_function_is_called) @test(sake::win64 what_is_not_listed_is_named)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 関数を呼ぶ途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (64 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Loans, &mut Env, ThreadId, Exit, Option<kome::MemFault>) -> Result<(), End>)]
    pub(crate) fn stopped64(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, exit: Exit, kome_fault: Option<kome::MemFault>) -> Result<(), End> {
        let cpu = self.task_wide(thread)?.cpu;
        let eip = near(cpu.rip, cpu.rip)?;
        match exit {
            Exit::Gate(addr) => self.entered64(loans, env, thread, &cpu, near(cpu.rip, addr.get())?),
            Exit::TimeStamp => {
                let (eax, edx) = crate::win::ticks::return_words_64(crate::win::calls::time_stamp_count(env.kernel.now()));
                let task = self.task_wide(thread)?;
                task.cpu.set_reg(Reg::Rax, u64::from(eax));
                task.cpu.set_reg(Reg::Rdx, u64::from(edx));
                task.cpu.rip = cpu.rip.wrapping_add(2);
                Ok(env.kernel.continue_thread(thread)?)
            }
            Exit::Fault(MemFault { addr, access, cause }) => self.raise_fault(env, thread, eip, MemFault { addr: near(cpu.rip, Addr64::get(addr))?, access, cause }, kome_fault),
            Exit::Trap(trap) => self.raise(env, thread, crate::run::exception(eip, narrow_trap(trap), u32::from(cpu.mxcsr.bits()))?),
            Exit::Unsupported(unsupported) => Err(End::Unsupported(Unsupported::instruction(eip, &unsupported.bytes, unsupported.len))),
            // Windows の SYSCALL の番号は版ごとに変わり、アプリは ntdll を通して呼ぶ。
            Exit::Syscall => Err(End::Unsupported(Unsupported::Instruction { eip: eip.wrapping_sub(2), bytes: vec![0x0F, 0x05] })),
            Exit::Budget => Err(state("使い切った実行がサービス中になった")),
        }
    }

    /// 境界の番地 `addr` に x64 のコードが着いた。
    ///
    /// # 契約
    /// - 拒む: 表に無い関数、写せない引数、呼べない 32 ビットの関数なら `End`
    /// - 後: 関数なら呼び、手続きの戻り先なら呼んだ関数の続きへ、スレッドの戻り先なら終え、入口でない番地なら access violation @test(sake::win64 every_listed_function_is_called) @test(sake::win64 what_is_not_listed_is_named)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 関数を呼ぶ途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Loans, &mut Env, ThreadId, &Cpu, u32) -> Result<(), End>)]
    fn entered64(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, cpu: &Cpu, addr: u32) -> Result<(), End> {
        match self.target_at(addr).cloned() {
            Some(GateTarget::Wide(wide)) => self.call_wide(env, thread, cpu, wide),
            Some(GateTarget::PortableImport(spec)) => self.call_portable(env, thread, cpu, spec),
            Some(GateTarget::Unwinder(primitive)) => self.call_primitive(env, thread, cpu, primitive),
            Some(GateTarget::Missing { module, symbol }) => Err(End::Unsupported(Unsupported::Import { module, symbol })),
            Some(GateTarget::ThreadReturn) => {
                self.leave_wide(thread);
                let (code, _) = crate::win::ticks::return_words_64(cpu.reg(Reg::Rax));
                let esp = self.flat_stack(thread)?;
                let reply = self.end_thread(loans, env, thread, code)?;
                self.reply(env, thread, Frame { ret: addr, esp }, reply)
            }
            Some(GateTarget::CallbackReturn) if self.handler_returned(env, thread, cpu)? => Ok(()),
            Some(GateTarget::CallbackReturn) if self.left_callback(env, thread, cpu)? => self.callback_returned(loans, env, thread),
            Some(
                GateTarget::CallbackReturn
                | GateTarget::WaveService
                | GateTarget::TimerService
                | GateTarget::Attach
                | GateTarget::Api(_)
                | GateTarget::Method(..)
                | GateTarget::ExceptionReturn
                | GateTarget::NestedException
                | GateTarget::NestedUnwind
                | GateTarget::BottomHandler
                | GateTarget::GuardHandler
                | GateTarget::Segmented
                | GateTarget::Procedure(_)
                | GateTarget::PortableFrame(_)
                | GateTarget::WideReturn,
            )
            | None => self.raise(env, thread, violation(addr, addr, Touch::Execute)),
        }
    }

    /// 関数 `wide` の引数を 32 ビットのスタックへ写し、32 ビットの関数を呼ぶ。
    ///
    /// # 契約
    /// - 拒む: 写せない引数、呼べない 32 ビットの関数、スレッドを続けられなければ `End`
    /// - 後: 幅で形の変わる構造体は写しの番地を渡す。引数の場所を読めなければ access violation @test(sake::win64 every_listed_function_is_called) @test(sake::win64 what_does_not_fit_is_named)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 32 ビットのスタックへ書いた後で止まる
    ///
    /// 篩型で絞らない: 値はどれでも (収まらなければ断る)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, &Cpu, Box<Wide>) -> Result<(), End>)]
    fn call_wide(&mut self, env: &mut Env<'_>, thread: ThreadId, cpu: &Cpu, wide: Box<Wide>) -> Result<(), End> {
        let process = self.core.process;
        let api = wide.name;
        let stop = |why| lost(api, why);
        let rip = near(cpu.rip, cpu.rip)?;
        let stack = match self.spilled_values(env, cpu, call::spilled(&wide.function))? {
            Ok(stack) => stack,
            Err(fault) => return self.raise(env, thread, access_violation(rip, fault)),
        };
        let integers = INTEGER_ARGS.map(|reg| cpu.reg(reg));
        let floats = [0, 1, 2, 3].map(|number| cpu.xmm(XmmReg::from_bits(number)));
        let values = call::gather(&wide.function, integers, floats, &stack).ok_or(state("引数の数"))?;
        let mut args = call::lower(&wide.function, &values).map_err(stop)?;
        message::lower(api, &values, &mut args).map_err(|_| state("x64 から渡すメッセージの中身の形"))?;

        let import = Import { module: format!("{}.dll", wide.module).into(), symbol: Symbol::Name(api.to_owned()), slot: 0 };
        let entry = self.bind(&import)?;
        let ret = self.gate_address(GateTarget::WideReturn).ok_or(state("x64 へ戻る入口"))?;
        let esp = self.leave_for_flat(env, thread)?;

        let mut top = esp;
        let mut copies = Vec::new();
        let mut words = vec![ret];
        for arg in args {
            match arg {
                Arg::Word(word) => words.push(word),
                Arg::Long(long) => words.extend(<[u32; 2]>::from(crate::win::ticks::return_words_64(long))),
                Arg::Inline { at, len } => match abi::read_vec(process, env, Va::new(at), len.next_multiple_of(4)).or_fault()? {
                    Ok(bytes) => words.extend(bytes.as_chunks().0.iter().copied().map(u32::from_le_bytes)),
                    Err(fault) => return self.raise(env, thread, access_violation(rip, fault)),
                },
                Arg::Copy(copy) => {
                    let (_, len) = copy.lengths().map_err(stop)?;
                    let bytes = match abi::read_vec(process, env, Va::new(copy.at), len).or_fault()? {
                        Ok(bytes) => copy.narrowed(&bytes).map_err(stop)?,
                        Err(fault) => return self.raise(env, thread, access_violation(rip, fault)),
                    };
                    top = self.place_flat(env, top, &bytes)?;
                    copies.push((copy, Va::new(top)));
                    words.push(top);
                }
            }
        }
        self.task_wide(thread)?.levels.push(Level::Flat { after: After::Api { wide, copies }, esp });
        self.enter_flat(env, thread, entry, (top, &words))
    }

    /// x64 の呼び出しの、レジスタに載らずスタックに積まれた `count` 個の値。
    fn spilled_values(&self, env: &mut Env<'_>, cpu: &Cpu, count: usize) -> Result<Result<Vec<u64>, sake_cpu::exec::MemFault>, End> {
        // 引数は四つ目までレジスタ、その先は戻り先と 32 バイトの置き場の上。
        let at = Va::new(near(cpu.rip, cpu.reg(Reg::Rsp).wrapping_add(STACK_ARGS))?);
        let mut rest = vec![[0u8; 8]; count];
        let read = abi::read_into(self.core.process, env, at, rest.as_flattened_mut()).or_fault()?;
        Ok(read.map(|()| rest.into_iter().map(u64::from_le_bytes).collect()))
    }

    /// 32 ビットの関数を呼ぶ前の、32 ビットのスタックの先頭。最後のエラーを TEB64 から写す。
    fn leave_for_flat(&mut self, env: &mut Env<'_>, thread: ThreadId) -> Result<u32, End> {
        let teb = self.task_wide(thread)?.teb;
        let narrow = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?;
        let (esp, narrow_teb) = (narrow.cpu.reg(sake_cpu::Reg::Esp), narrow.teb);
        // アプリはスレッド環境の最後のエラーを直に書ける。
        copy_word(self.core.process, env, teb.wrapping_add(TEB64_LAST_ERROR), narrow_teb.wrapping_add(TEB_LAST_ERROR))?;
        Ok(esp)
    }

    /// 両方の幅の引数を受ける関数 `spec` を呼ぶ。値は幅を変えずに渡す。
    ///
    /// # 契約
    /// - 拒む: 引数を置けないか、スレッドを続けられなければ `End`
    /// - 後: 引数の値をそのまま持つ呼び出しになる。引数の場所を読めなければ access violation @test(sake::guests x64prng::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 32 ビットのスタックへ書いた後で止まる
    ///
    /// 篩型で絞らない: 値はどれでも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, &Cpu, &Api) -> Result<(), End>)]
    fn call_portable(&mut self, env: &mut Env<'_>, thread: ThreadId, cpu: &Cpu, spec: &'static Api) -> Result<(), End> {
        let count = usize::from(spec.args);
        let stack = match self.spilled_values(env, cpu, call::stacked(count))? {
            Ok(stack) => stack,
            Err(fault) => return self.raise(env, thread, access_violation(near(cpu.rip, cpu.rip)?, fault)),
        };
        let values = call::integer_values(count, INTEGER_ARGS.map(|reg| cpu.reg(reg)), &stack).ok_or(state("引数の数"))?;
        let entry = self.gate_address(GateTarget::PortableFrame(spec)).ok_or(End::Unsupported(Unsupported::TooManyImports))?;
        let ret = self.gate_address(GateTarget::WideReturn).ok_or(state("x64 へ戻る入口"))?;
        let esp = self.leave_for_flat(env, thread)?;
        let mut words = vec![ret];
        words.extend(call::slot_words(&values));
        self.task_wide(thread)?.levels.push(Level::Flat { after: After::PortableRow(spec), esp });
        self.enter_flat(env, thread, entry, (esp, &words))
    }

    /// 32 ビットの関数が戻った。答えと出力の構造体を広げて、x64 のコードの戻り先から続ける。
    ///
    /// # 契約
    /// - 拒む: 32 ビットの関数を呼んでいないか、写せない答えか、スレッドを続けられなければ `End`
    /// - 後: RAX は広げた答え。出力の構造体は、関数が書いた答えのときだけ写す。戻り先を読めないか出力へ書けなければ access violation @test(sake::win64 every_listed_function_is_called)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 構造体を写した後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId) -> Result<(), End>)]
    pub(in crate::win) fn resume_wide(&mut self, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
        let process = self.core.process;
        let Some(Level::Flat { after, esp }) = self.task_wide(thread)?.levels.pop() else { return Err(state("32 ビットの関数を呼んでいない")) };
        let narrow = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
        let (eax, edx) = (narrow.cpu.reg(sake_cpu::Reg::Eax), narrow.cpu.reg(sake_cpu::Reg::Edx));
        narrow.cpu.set_reg(sake_cpu::Reg::Esp, esp);
        let narrow_teb = narrow.teb;
        let WideTask { cpu, teb, .. } = self.task_wide(thread)?;
        let (rip, rsp, teb) = (near(cpu.rip, cpu.rip)?, cpu.reg(Reg::Rsp), *teb);
        copy_word(process, env, narrow_teb.wrapping_add(TEB_LAST_ERROR), teb.wrapping_add(TEB64_LAST_ERROR))?;
        let (wide, copies) = match after {
            After::Api { wide, copies } => (wide, copies),
            After::Portable => return self.return_to_wide(env, thread, (rip, rsp), Some(call::joined(call::Returned { eax, edx }))),
            After::PortableRow(spec) => return self.return_to_wide(env, thread, (rip, rsp), portable_answer(spec, call::Returned { eax, edx })),
            After::Start { entry } => {
                if let Some((start, parameter)) = entry {
                    let cpu = &mut self.task_wide(thread)?.cpu;
                    cpu.set_reg(Reg::Rcx, u64::from(parameter.get()));
                    cpu.set_reg(Reg::Rdx, u64::from(start.get()));
                }
                return Ok(env.kernel.continue_thread(thread)?);
            }
        };

        let written = wide.written.applies(eax);
        for (copy, at) in copies.into_iter().filter(|(copy, _)| (written || message::always_written(*copy)) && copy.direction != Direction::Read) {
            let (from, to) = copy.lengths().map_err(|why| lost(wide.name, why))?;
            let from = abi::read_vec(process, env, at, from).or_fault()?.map_err(|_| state("32 ビットのスタックを読めない"))?;
            let to = abi::read_vec(process, env, Va::new(copy.at), to).or_fault()?;
            let stored = match to {
                Ok(mut to) => {
                    copy.widened(&from, &mut to).map_err(|why| lost(wide.name, why))?;
                    abi::write_bytes(process, env, Va::new(copy.at), &to).or_fault()?
                }
                Err(fault) => Err(fault),
            };
            if let Err(fault) = stored {
                return self.raise(env, thread, access_violation(rip, fault));
            }
        }
        self.return_to_wide(env, thread, (rip, rsp), call::answer(wide.function.answer, call::Returned { eax, edx }))
    }

    /// x64 のコードの戻り先 (RSP の指す 8 バイト) へ戻る。答えがあれば RAX に置く。
    fn return_to_wide(&mut self, env: &mut Env<'_>, thread: ThreadId, (rip, rsp): (u32, u64), answer: Option<u64>) -> Result<(), End> {
        let mut ret = [0; 8];
        if let Err(fault) = abi::read_into(self.core.process, env, Va::new(near(u64::from(rip), rsp)?), &mut ret).or_fault()? {
            return self.raise(env, thread, access_violation(rip, fault));
        }
        let cpu = &mut self.task_wide(thread)?.cpu;
        if let Some(value) = answer {
            cpu.set_reg(Reg::Rax, value);
        }
        cpu.set_reg(Reg::Rsp, rsp.wrapping_add(8));
        cpu.rip = u64::from_le_bytes(ret);
        env.kernel.continue_thread(thread)?;
        Ok(())
    }
}

/// スレッド環境の語を `from` から `to` へ写す。
///
/// # 契約
/// - 拒む: どちらかに触れられないか、kome の失敗なら `End`
/// - 後: `to` の語は `from` の語 @test(sake::guests x64call::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 理由を覚える
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, Va) -> Result<(), End>)]
pub(super) fn copy_word(process: ProcessId, env: &mut Env<'_>, from: Va, to: Va) -> Result<(), End> {
    abi::batch(process, env, |memory| {
        let value = memory.read_u32(from)?;
        memory.write_u32(to, value)
    })?
    .map_err(|_| state("スレッド環境の最後のエラーを写せない"))
}
