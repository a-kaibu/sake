//! x64 の入口・例外で止まった後の処理と、32 ビットの関数の呼び出し。

use kome::{ProcessId, ThreadId};
use sake_isa::{Addr64, MemFault};
use sake_win64::call::{self, Arg, Copy};
use sake_win64::types::{Direction, Lost, Value};
use sake_x64::exec::Exit;
use sake_x64::inst::Trap;
use sake_x64::{Cpu, Reg, XmmReg};

use super::apis::{Wide, Written};
use super::load::LAST_ERROR;
use super::Task;
use crate::end::{End, Touch, Unsupported};
use crate::guest::Va;
use crate::pe::{Import, Symbol};
use crate::win::env::abi::{self, Guest};
use crate::win::{Env, Frame, GateTarget, TEB_LAST_ERROR, Windows, access_violation, state, violation};

/// 呼び出し側が戻り先の上に空ける、レジスタの引数の置き場 (32 バイト) の次。5 番目からの引数がある。
const STACK_ARGS: u64 = 40;

/// 呼び合いの段。一つの段は、内側の関数が戻るまで外側の状態を持つ。
#[derive(Debug)]
pub(super) enum Level {
    /// 32 ビットの関数の中。`esp` は呼ぶ前の 32 ビットのスタック。
    Flat {
        /// 戻ったときの続き。
        after: After,
        /// 呼ぶ前の 32 ビットのスタック。
        esp: u32,
    },
    /// 例外か終わり。x64 のコードへは戻らない。
    Leaving,
}

/// 32 ビットの関数が戻ったときの続き。
#[derive(Debug)]
pub(super) enum After {
    /// スレッドの初めの、32 ビットの仕事が済んだ。
    Start,
    /// API が戻った。答えと写しを広げて返す。
    Api {
        /// 関数。
        wide: Box<Wide>,
        /// 写しと、その 32 ビットのスタックでの番地。
        copies: Vec<(Copy, Va)>,
    },
}

/// 関数 `api` の値が写せないときの、止まる理由。
///
/// # 契約
/// - 後: 関数の名前と理由 @test(sake::win64 what_does_not_fit_is_named)
///
/// 篩型で絞らない: 番地はどの値でも (写すだけ)
#[flux_rs::spec(fn(&str, Lost) -> End)]
const fn lost(api: &'static str, lost: Lost) -> End {
    End::Unsupported(Unsupported::Wide { api, lost })
}

/// 番地 `rip` の 32 ビットの部分 (例外の記録に使う)。
///
/// # 契約
/// - 後: 32 ビットに収まらなければ一番大きい番地
///
/// 篩型で絞らない: 番地はどの値でも
#[flux_rs::spec(fn(u64) -> u32)]
fn low(rip: u64) -> u32 {
    u32::try_from(rip).unwrap_or(u32::MAX)
}

/// x64 の CPU の例外 `trap` を、同じ番号の例外になる 32 ビットの CPU の例外にする。
///
/// # 契約
/// - 後: #GP と #SS は番地の無いアクセス違反、他は同じ例外 @test(sake::win64 an_exception_in_x64_code_is_named)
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
    #[flux_rs::spec(fn(&mut Self, ThreadId) -> Result<&mut Task, End>)]
    fn task_wide(&mut self, thread: ThreadId) -> Result<&mut Task, End> {
        self.win64.tasks.as_mut().and_then(|tasks| tasks.get_mut(&thread)).ok_or(state("x64 のスレッドの状態が無い"))
    }

    /// 実行した後の CPU の状態を書き戻す。
    ///
    /// # 契約
    /// - 拒む: x64 の形のスレッドでなければ `End`
    /// - 後: 状態は `cpu`
    /// - 変える: self
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&mut Self, ThreadId, Cpu) -> Result<(), End>)]
    pub(crate) fn set_task64(&mut self, thread: ThreadId, cpu: Cpu) -> Result<(), End> {
        self.task_wide(thread)?.cpu = cpu;
        Ok(())
    }

    /// スレッドが x64 のコードを離れる (例外を配るか、終わる)。x64 のコードの中でなければ何もしない。
    ///
    /// # 契約
    /// - 後: 以後のスレッドは 32 ビットの形で走る @test(sake::win64 an_exception_in_x64_code_is_named)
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
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, Exit, Option<kome::MemFault>) -> Result<(), End>)]
    pub(crate) fn stopped64(&mut self, env: &mut Env<'_>, thread: ThreadId, exit: Exit, kome_fault: Option<kome::MemFault>) -> Result<(), End> {
        self.quiet_ended(env)?;
        let cpu = self.task_wide(thread)?.cpu;
        let eip = low(cpu.rip);
        match exit {
            Exit::Gate(addr) => self.entered64(env, thread, &cpu, low(addr.get())),
            Exit::TimeStamp => {
                let (eax, edx) = crate::win::calls::return_words_64(crate::win::calls::time_stamp_count(env.kernel.now()));
                let task = self.task_wide(thread)?;
                task.cpu.set_reg(Reg::Rax, u64::from(eax));
                task.cpu.set_reg(Reg::Rdx, u64::from(edx));
                task.cpu.rip = cpu.rip.wrapping_add(2);
                Ok(env.kernel.continue_thread(thread)?)
            }
            Exit::Fault(MemFault { addr, access, cause }) => self.raise_fault(env, thread, eip, MemFault { addr: low(Addr64::get(addr)), access, cause }, kome_fault),
            Exit::Trap(trap) => self.raise(env, thread, crate::run::exception(eip, narrow_trap(trap), u32::from(cpu.mxcsr.bits()))?),
            Exit::Unsupported(unsupported) => {
                let bytes = unsupported.bytes.get(..usize::from(unsupported.len)).unwrap_or(&unsupported.bytes).to_vec();
                Err(End::Unsupported(Unsupported::Instruction { eip, bytes }))
            }
            // Windows の SYSCALL の番号は版ごとに変わり、アプリは ntdll を通して呼ぶ。
            Exit::Syscall => Err(End::Unsupported(Unsupported::Instruction { eip: eip.wrapping_sub(2), bytes: vec![0x0F, 0x05] })),
            Exit::Budget => Err(state("使い切った実行がサービス中になった")),
        }
    }

    /// 境界の番地 `addr` に x64 のコードが着いた。
    ///
    /// # 契約
    /// - 拒む: 表に無い関数、写せない引数、呼べない 32 ビットの関数なら `End`
    /// - 後: 関数なら呼び、スレッドの戻り先なら終え、入口でない番地なら access violation @test(sake::win64 every_listed_function_is_called) @test(sake::win64 what_is_not_listed_is_named)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 関数を呼ぶ途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, &Cpu, u32) -> Result<(), End>)]
    fn entered64(&mut self, env: &mut Env<'_>, thread: ThreadId, cpu: &Cpu, addr: u32) -> Result<(), End> {
        match self.target_at(addr).cloned() {
            Some(GateTarget::Wide(wide)) => self.call_wide(env, thread, cpu, wide),
            Some(GateTarget::Missing { module, symbol }) => Err(End::Unsupported(Unsupported::Import { module, symbol })),
            Some(GateTarget::ThreadReturn) => {
                self.leave_wide(thread);
                let (code, _) = crate::win::calls::return_words_64(cpu.reg(Reg::Rax));
                let esp = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu.reg(sake_cpu::Reg::Esp);
                let reply = self.end_thread(env, thread, code)?;
                self.reply(env, thread, Frame { ret: addr, esp }, reply)
            }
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
                | GateTarget::Segmented
                | GateTarget::Procedure(_)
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
        // 引数は四つ目までレジスタ、その先は戻り先と 32 バイトの置き場の上。
        let first = [Reg::Rcx, Reg::Rdx, Reg::R8, Reg::R9];
        let more = wide.function.params.len().saturating_sub(first.len());
        let at = Va::new(low(cpu.reg(Reg::Rsp).wrapping_add(STACK_ARGS)));
        let mut rest = vec![[0u8; 8]; more];
        if let Err(fault) = abi::read_into(process, env, at, rest.as_flattened_mut()).or_fault()? {
            return self.raise(env, thread, access_violation(low(cpu.rip), fault));
        }
        let mut values = Vec::with_capacity(wide.function.params.len());
        for (index, param) in wide.function.params.iter().enumerate() {
            values.push(match (first.get(index), param) {
                (Some(_), Value::Single | Value::Double) => {
                    let [value, _]: [u64; 2] = halves(cpu.xmm(XmmReg::ALL.get(index).copied().ok_or(state("小数の引数の番号"))?));
                    value
                }
                (Some(reg), Value::Word | Value::Plain(_) | Value::Pointed(_)) => cpu.reg(*reg),
                (None, _) => rest.get(index.saturating_sub(first.len())).copied().map(u64::from_le_bytes).ok_or(state("引数の数"))?,
            });
        }
        if wide.kept.iter().any(|kept| values.get(*kept).is_some_and(|value| *value != 0)) {
            return Err(stop(Lost::Kept));
        }
        let args = call::lower(&wide.function, &values).map_err(stop)?;

        let import = Import { module: format!("{}.dll", wide.module).into(), symbol: Symbol::Name(api.to_owned()), slot: 0 };
        let entry = self.bind(&import)?;
        let ret = self.gate_address(GateTarget::WideReturn).ok_or(state("x64 へ戻る入口"))?;
        let teb = self.task_wide(thread)?.teb;
        let narrow = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?;
        let (esp, narrow_teb) = (narrow.cpu.reg(sake_cpu::Reg::Esp), narrow.teb);
        // アプリはスレッド環境の最後のエラーを直に書ける。
        copy_word(process, env, teb.wrapping_add(LAST_ERROR), narrow_teb.wrapping_add(TEB_LAST_ERROR))?;

        let mut top = esp;
        let mut copies = Vec::new();
        let mut words = vec![ret];
        for arg in args {
            match arg {
                Arg::Word(word) => words.push(word),
                Arg::Long(long) => words.extend(<[u32; 2]>::from(crate::win::calls::return_words_64(long))),
                Arg::Inline { at, len } => match abi::read_vec(process, env, Va::new(at), len.next_multiple_of(4)).or_fault()? {
                    Ok(bytes) => words.extend(bytes.as_chunks().0.iter().copied().map(u32::from_le_bytes)),
                    Err(fault) => return self.raise(env, thread, access_violation(low(cpu.rip), fault)),
                },
                Arg::Copy(copy) => {
                    let (_, len) = copy.lengths().map_err(stop)?;
                    let bytes = match abi::read_vec(process, env, Va::new(copy.at), len).or_fault()? {
                        Ok(bytes) => copy.narrowed(&bytes).map_err(stop)?,
                        Err(fault) => return self.raise(env, thread, access_violation(low(cpu.rip), fault)),
                    };
                    top = top.wrapping_sub(u32::try_from(bytes.len()).map_err(|_| state("写しの長さ"))?) & !7;
                    abi::write_bytes(process, env, Va::new(top), &bytes).or_fault()?.map_err(|_| state("32 ビットのスタックへ書けない"))?;
                    copies.push((copy, Va::new(top)));
                    words.push(top);
                }
            }
        }
        top = top.wrapping_sub(u32::try_from(words.len()).map_err(|_| state("引数の数"))?.wrapping_mul(4));
        let frame: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        abi::write_bytes(process, env, Va::new(top), &frame).or_fault()?.map_err(|_| state("32 ビットのスタックへ書けない"))?;
        self.task_wide(thread)?.levels.push(Level::Flat { after: After::Api { wide, copies }, esp });
        let cpu = &mut self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        cpu.set_reg(sake_cpu::Reg::Esp, top);
        cpu.eip = entry;
        env.kernel.continue_thread(thread)?;
        Ok(())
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
        let Task { cpu, teb, .. } = self.task_wide(thread)?;
        let (rip, rsp, teb) = (low(cpu.rip), cpu.reg(Reg::Rsp), *teb);
        copy_word(process, env, narrow_teb.wrapping_add(TEB_LAST_ERROR), teb.wrapping_add(LAST_ERROR))?;
        let After::Api { wide, copies } = after else { return Ok(env.kernel.continue_thread(thread)?) };

        let written = match wide.written {
            Written::Nothing => false,
            Written::Always => true,
            Written::NonZero => eax != 0,
            Written::Zero => eax == 0,
        };
        for (copy, at) in copies.into_iter().filter(|(copy, _)| written && copy.direction != Direction::Read) {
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
        let mut ret = [0; 8];
        if let Err(fault) = abi::read_into(process, env, Va::new(low(rsp)), &mut ret).or_fault()? {
            return self.raise(env, thread, access_violation(rip, fault));
        }
        let cpu = &mut self.task_wide(thread)?.cpu;
        if let Some(value) = call::answer(wide.function.answer, eax, edx) {
            cpu.set_reg(Reg::Rax, value);
        }
        cpu.set_reg(Reg::Rsp, rsp.wrapping_add(8));
        cpu.rip = u64::from_le_bytes(ret);
        env.kernel.continue_thread(thread)?;
        Ok(())
    }
}

/// 128 ビットの値の、下と上の半分。
///
/// # 契約
/// - 後: 下、上の順 @test(sake-win64::call tests::values_are_pushed_by_size)
fn halves(value: u128) -> [u64; 2] {
    let bytes = value.to_le_bytes();
    let (parts, _) = bytes.as_chunks::<8>();
    let mut out = [0; 2];
    out.iter_mut().zip(parts).for_each(|(to, from)| *to = u64::from_le_bytes(*from));
    out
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
fn copy_word(process: ProcessId, env: &mut Env<'_>, from: Va, to: Va) -> Result<(), End> {
    abi::batch(process, env, |memory| {
        let value = memory.read_u32(from)?;
        memory.write_u32(to, value)
    })?
    .map_err(|_| state("スレッド環境の最後のエラーを写せない"))
}
