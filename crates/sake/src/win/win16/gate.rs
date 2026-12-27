//! 16 ビットの入口・割り込み・例外で止まった後の処理。

use sake_win16::far::{self, FarPointer, Linear, LowWord, Moved, low_word, popped, pushed, pushed_even, with_low_word};
use sake_save::Save;
use kome::ThreadId;
use sake_cpu::Reg;
use sake_cpu::segmented::exec::Stop;
use sake_cpu::segmented::{Exception as Fault, SegCpu, SegReg};

use sake_win16::registers::Answered;
use super::message::{self, Last, Narrow};
use super::thunk::Param;
use super::world::loaded;
use super::{ENTRY_SLOT, Task, outside};
use crate::end::{End, Exception, Touch, Unsupported};
use crate::guest::Va;
use crate::win::leaf::{Loans, by_row};
use crate::win::api::Dll;
use crate::win::env::abi::{self, Guest};
use crate::win::error::{STATUS_ILLEGAL_INSTRUCTION, STATUS_INTEGER_DIVIDE_BY_ZERO};
use crate::win::{Env, Frame, GateTarget, Windows, access_violation, state, violation};

/// 一つの呼び出し。
#[derive(Debug)]
pub(super) struct Call16 {
    pub(super) thread: ThreadId,
    /// 引数 (書いた順)。
    pub(super) args: Vec<u32>,
    /// 引数の後ろの、スタックの番地 (C の規約の可変個の引数)。
    pub(super) rest: Va,
}

impl Call16 {
    /// ただ一つの引数。
    ///
    /// # 契約
    /// - 拒む: 引数の数が一つでなければ `End`
    /// - 後: その引数 @test(sake::win16 the_local_heap_keeps_its_bytes)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    pub(super) fn only(&self) -> Result<u32, End> {
        let [value] = self.args[..] else { return Err(state("引数の数")) };
        Ok(value)
    }
}

/// 関数の答え。
#[derive(Debug)]
pub(super) enum Reply16 {
    /// AX (と DX) に値を返す。
    Return(u32),
    /// レジスタは処理が決めた。
    Keep,
    /// 32 ビットの関数を呼ぶ。
    Flat(Flat),
    /// スレッドをこの終了コードで終える。
    End(u32),
}

/// 32 ビットの関数への引数の一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Arg {
    /// 値。
    Value(u32),
    /// 32 ビットのスタックに置いた写しの番地。
    Bytes(Vec<u8>),
    /// 最後の 4 バイトが写し `then` の番地になる写しの番地。
    Linked { bytes: Vec<u8>, then: Vec<u8> },
}

/// 32 ビットの関数の呼び出し。
#[derive(Debug)]
pub(super) struct Flat {
    pub(super) dll: Dll,
    pub(super) name: &'static str,
    pub(super) args: Vec<Arg>,
    pub(super) back: AfterFlat,
    /// 受け取り方が使う値 (16 ビットの引数など)。
    pub(super) keep: Vec<u32>,
}

/// 32 ビットの関数が戻った所。
#[derive(Debug)]
pub(super) struct Returned {
    /// 戻った値。
    pub(super) value: u32,
    pub(super) keep: Vec<u32>,
    /// [`Arg::Bytes`] と [`Arg::Linked`] を置いた番地 (引数の順)。
    pub(super) scratch: Vec<Va>,
}

/// 32 ビットの関数の戻った値の受け取り方 (答えは DX:AX)。
#[derive(Clone, Copy, Debug, Save)]
pub(super) enum AfterFlat {
    /// 値をそのまま返す。
    #[save(1)]
    Plain,
    /// 表の関数の引数と答えの種類の通り。
    #[save(2)]
    Thunk(#[save(1)] &'static Api16),
    /// ウィンドウのハンドルを 16 ビットの番号にする (CreateWindow)。
    #[save(3)]
    Window,
    /// 既定の手続きが書いた構造体を写す (DefWindowProc)。
    #[save(4)]
    Defaulted,
    /// 取り出したメッセージを写す (GetMessage・PeekMessage)。
    #[save(5)]
    Message,
    /// 描画の道具の中身を写す (GetObject)。
    #[save(6)]
    Object,
    /// 文字列の大きさを DX:AX に詰める (GetTextExtent)。
    #[save(7)]
    Extent,
    /// 書体の寸法を写す (GetTextMetrics)。
    #[save(8)]
    Metrics,
    /// DC を返すウィンドウのクラスの形を受け取り、表の関数を呼ぶ (ReleaseDC・EndPaint)。
    #[save(9)]
    ClassStyle(#[save(1)] &'static Api16),
    /// 手続きの番地を far の番地にする (GetWindowLong・SetWindowLong)。
    #[save(10)]
    Procedure,
    /// モジュールの実体を 16 ビットの実体にする (GetWindowWord)。
    #[save(11)]
    Instance,
}

/// 16 ビットの手続きが戻った後の、32 ビットの呼び出し元への値の返し方 (DX:AX と 16 ビットのスタックの写しの番地)。
#[derive(Clone, Copy, Debug, Save)]
pub(super) enum Settle {
    /// DX:AX をそのまま返す。
    #[save(1)]
    Unchanged,
    /// 16 ビットの番号のハンドルを 32 ビットにする。
    #[save(2)]
    Handle,
    /// 手続きが写しで変えた欄を、元の構造体へ写す。
    #[save(3)]
    Written,
    /// 手続きが写しに書いた文字列を写す。
    #[save(4)]
    Filled,
}

/// 形の切り替わりの一段。
#[derive(Debug, Save)]
pub(super) enum Level {
    /// 16 ビットから 32 ビットの関数を呼んでいる。
    #[save(1)]
    Flat { #[save(1)] back: AfterFlat, #[save(2)] keep: Vec<u32>, #[save(3)] scratch: Vec<Va>, #[save(4)] esp: u32 },
    /// 32 ビットから 16 ビットの手続きを呼んでいる。
    #[save(2)]
    Procedure { #[save(1)] answer: Settle, #[save(2)] keep: Vec<u32>, #[save(3)] scratch: Vec<Va>, #[save(4)] frame: Frame, #[save(5)] cpu: Box<SegCpu>, #[save(6, absent = ProcedureKind::Window)] kind: ProcedureKind },
    /// タスクは終わるか、例外を配っている。
    #[save(3)]
    Leaving,
}

/// 処理の関数。
#[derive(Clone, Copy, Debug)]
pub(super) struct Handler16(pub(super) fn(&mut Windows, &mut Env<'_>, &Call16) -> Result<Reply16, End>);

/// 16 ビットの関数。
#[derive(Debug)]
pub(super) struct Api16 {
    pub(super) module: &'static str,
    pub(super) name: &'static str,
    pub(super) params: &'static [Param],
    pub(super) call: Call,
}

by_row!(&'static Api16, super::kernel::find);

/// 関数の作り。
#[derive(Clone, Copy, Debug)]
pub(super) enum Call {
    /// 専用の処理。
    Own(Handler16),
    /// 引数の幅を変えて 32 ビットの関数を呼ぶ。
    Thunk { dll: Dll, name: &'static str, answer: super::thunk::Outcome },
}

/// 入口の位置を 16 ビットにする。
fn low_offset(offset: u32) -> Result<u16, End> {
    u16::try_from(offset).map_err(|_| state("入口の位置"))
}

/// 16 ビットの手続きの戻り先の位置。
const PROCEDURE_RETURN: u32 = 0xFFFC;

/// API の入口の一つ。
#[derive(Clone, Debug, Save)]
pub enum Entry {
    /// 実装している関数。
    #[save(1)]
    Api(#[save(1)] &'static Api16),
    /// 実装していない関数。
    #[save(2)]
    Missing { #[save(1)] module: String, #[save(2)] symbol: String },
    /// 32 ビットの側の手続き。16 ビットの側が SetWindowLong などで受け取った番地。
    #[save(3)]
    Procedure32(#[save(1)] u32),
}

impl Windows {
    /// タスクの状態。
    #[flux_rs::spec(fn(&mut Self, ThreadId) -> Result<&mut Task, End>)]
    pub(super) fn task(&mut self, thread: ThreadId) -> Result<&mut Task, End> {
        self.win16.system.as_mut().and_then(|system| system.tasks.get_mut(&thread)).ok_or(state("16 ビットのタスクの状態が無い"))
    }

    /// far ポインター `far` の番地。
    ///
    /// # 契約
    /// - 拒む: セレクターが無いか、位置がセグメントの外なら `None`
    /// - 後: セグメントの基底に位置を足した番地 @test(sake::win16 what_is_not_listed_is_named)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    pub(super) fn linear(&self, far: u32) -> Option<Va> {
        let [low, high, selector_low, selector_high] = far.to_le_bytes();
        let descriptor = self.descriptor(u16::from_le_bytes([selector_low, selector_high]))?;
        let offset = u32::from(u16::from_le_bytes([low, high]));
        (offset <= descriptor.last).then(|| Va::new(far::linear(Linear { base: descriptor.base, offset })))
    }

    /// 16 ビットの形で走ったスレッドの CPU の状態を覚える。
    ///
    /// # 契約
    /// - 拒む: 16 ビットのタスクが無ければ `End`
    /// - 後: 次に走るときの状態は `cpu` @test(sake::win16 a_task_starts_with_its_registers)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, ThreadId, SegCpu) -> Result<(), End>)]
    pub(crate) fn set_segmented(&mut self, thread: ThreadId, cpu: SegCpu) -> Result<(), End> {
        self.task(thread)?.cpu = cpu;
        Ok(())
    }

    /// 16 ビットの形で走ったスレッドが `stop` で止まった。
    ///
    /// # 契約
    /// - 拒む: 扱わない割り込み・命令か、kome の失敗なら `End`
    /// - 後: 入口なら関数を呼び、手続きの戻り先なら 32 ビットの側へ戻り、例外なら配る @test(sake::win16 a_task_starts_with_its_registers) @test(sake::win16 a_fault_ends_the_task)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 処理の途中で止まる
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Loans, &mut Env, ThreadId, Stop) -> Result<(), End>)]
    pub(crate) fn stopped16(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, stop: Stop) -> Result<(), End> {
        if stop == Stop::Gate(PROCEDURE_RETURN) {
            return self.procedure_returned(env, thread);
        }
        let cpu = self.task(thread)?.cpu;
        let eip = far::linear(Linear { base: cpu.segments.cs.base, offset: cpu.cpu.eip });
        match stop {
            Stop::Gate(offset) => self.entered16(loans, env, thread, offset),
            Stop::Interrupt(0x21) => {
                let reply = super::kernel::dos(self, env, thread)?;
                self.reply16(loans, env, thread, reply)
            }
            Stop::Interrupt(vector) => Err(End::Unsupported(Unsupported::Interrupt(vector))),
            Stop::Memory(fault) => self.fault16(env, thread, access_violation(eip, fault)),
            Stop::Exception(fault) => {
                let plain = |code| Exception { code, eip, detail: crate::end::Detail::Plain };
                let exception = match fault {
                    Fault::Divide(_) => plain(STATUS_INTEGER_DIVIDE_BY_ZERO),
                    Fault::InvalidOpcode => plain(STATUS_ILLEGAL_INSTRUCTION),
                    Fault::Bound | Fault::NotPresent(_) | Fault::Stack(_) | Fault::Protection(_) | Fault::Float(_) | Fault::Simd(_) => violation(eip, u32::MAX, Touch::Read),
                };
                self.fault16(env, thread, exception)
            }
            Stop::Unsupported(unsupported) => Err(End::Unsupported(Unsupported::instruction(eip, &unsupported.bytes, unsupported.len))),
            Stop::Budget | Stop::SingleStep | Stop::Halt | Stop::TimeStamp => Err(state("16 ビットの形で起きない止まり方")),
        }
    }

    /// 16 ビットのプログラムの例外は、タスクを 32 ビットの未処理の例外と同じく終える。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 32 ビットの未処理の例外と同じくスレッドを終える @test(sake::win16 a_fault_ends_the_task)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 途中で止まる
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, Exception) -> Result<(), End>)]
    fn fault16(&mut self, env: &mut Env<'_>, thread: ThreadId, exception: Exception) -> Result<(), End> {
        self.task(thread)?.levels.push(Level::Leaving);
        self.raise(env, thread, exception)
    }

    /// API の入口 `offset` で止まった。
    ///
    /// # 契約
    /// - 拒む: 実装していない関数、読めない引数、kome の失敗なら `End`
    /// - 後: 引数を降ろして戻り先を CS:IP に入れ、関数の処理を呼ぶ @test(sake::win16 a_task_starts_with_its_registers) @test(sake::win16 what_is_not_listed_is_named)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 処理の途中で止まる
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Loans, &mut Env, ThreadId, u32) -> Result<(), End>)]
    fn entered16(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, offset: u32) -> Result<(), End> {
        let slot = u32::from(ENTRY_SLOT);
        let entry = if offset.is_multiple_of(slot) { offset.checked_div(slot).and_then(|index| usize::try_from(index).ok()) } else { None };
        let system = self.win16.running()?;
        let (api, forwarded) = match entry.and_then(|entry| system.entries.get(entry)) {
            Some(Entry::Api(api)) => (*api, None),
            // 受け取った番地を直に呼んだら、その手続きに CallWindowProc するのと同じ。
            Some(Entry::Procedure32(_)) => (&super::window::DIRECT, Some(FarPointer { selector: system.gate.get(), offset: low_offset(offset)? }.to_u32())),
            Some(Entry::Missing { module, symbol }) => return Err(End::Unsupported(Unsupported::Import { module: module.clone(), symbol: symbol.clone() })),
            None => return self.fault16(env, thread, violation(offset, offset, Touch::Execute)),
        };
        // 引数は書いた順に積むので、最後の引数が戻り先のすぐ上にある。
        let cpu = self.task(thread)?.cpu;
        let sp = low_word(cpu.cpu.reg(Reg::Esp));
        let bytes: usize = api.params.iter().map(|param| param.len()).sum();
        let mut frame = vec![0u8; bytes.saturating_add(4)];
        let at = Va::new(far::linear(Linear { base: cpu.segments.ss.base, offset: sp }));
        if let Err(fault) = abi::read_into(self.core.process, env, at, &mut frame).or_fault()? {
            return self.fault16(env, thread, access_violation(at.get(), fault));
        }
        let (ret, mut rest) = frame.split_first_chunk::<4>().ok_or(state("戻り先"))?;
        let mut args = Vec::new();
        for param in api.params.iter().rev() {
            let (head, left) = rest.split_at_checked(param.len()).ok_or(state("引数"))?;
            let mut word = [0; 4];
            word.iter_mut().zip(head).for_each(|(to, from)| *to = *from);
            let value = u32::from_le_bytes(word);
            args.push(value);
            rest = left;
        }
        args.extend(forwarded);
        args.reverse();
        let [a, b, c, d] = *ret;
        let (ip, cs) = (u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]));
        let after = popped(Moved { sp, bytes: u32::try_from(frame.len()).map_err(|_| state("引数の長さ"))? });
        // 戻り先は、関数の処理の前に読み込む (関数が別の所を呼び戻しても、戻る所はこの呼び出しのもの)。
        let segment = loaded(SegReg::Cs, cs, self.descriptor(cs));
        let Ok(segment) = segment else { return self.fault16(env, thread, violation(at.get(), u32::from(cs), Touch::Execute)) };
        let task = self.task(thread)?;
        task.cpu.segments.cs = segment;
        task.cpu.cpu.eip = u32::from(ip);
        task.cpu.cpu.set_reg(Reg::Esp, after);
        let call = Call16 { thread, args, rest: Va::new(far::linear(Linear { base: cpu.segments.ss.base, offset: after })) };
        let reply = match api.call {
            Call::Own(handler) => (handler.0)(self, env, &call)?,
            Call::Thunk { dll, name, .. } => Reply16::Flat(match super::thunk::styled(self, api, &call.args) {
                Some(asked) => asked,
                None => super::thunk::call(self, env, api, dll, name, &call.args)?,
            }),
        };
        self.reply16(loans, env, thread, reply)
    }

    /// 関数の答えを反映して、スレッドを実行待ちへ戻す。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 答えの通りにレジスタを決め、スレッドを実行待ちにする @test(sake::win16 a_task_starts_with_its_registers)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 途中で止まる
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Loans, &mut Env, ThreadId, Reply16) -> Result<(), End>)]
    fn reply16(&mut self, loans: &mut Loans<'_>, env: &mut Env<'_>, thread: ThreadId, reply: Reply16) -> Result<(), End> {
        match reply {
            Reply16::Return(value) => self.returned16(env, thread, value),
            Reply16::Keep => Ok(env.kernel.continue_thread(thread)?),
            Reply16::Flat(flat) => self.call_flat(env, thread, flat),
            Reply16::End(code) => {
                let reply = self.end_thread(loans, env, thread, code)?;
                self.task(thread)?.levels.push(Level::Leaving);
                let esp = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu.reg(Reg::Esp);
                self.reply(env, thread, Frame { ret: 0, esp }, reply)
            }
        }
    }

    /// 32 ビットの形に切り替え、32 ビットのスタックに引数と戻り先を積んで関数の頭へ移る。
    ///
    /// # 契約
    /// - 拒む: 32 ビットの側に無い関数、書けないスタック、kome の失敗なら `End`
    /// - 後: 引数と写しを 32 ビットのスタックに積み、関数の頭へ移る @test(sake::win16gui a_window_procedure_sees_narrow_messages)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 積む途中で止まる
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, Flat) -> Result<(), End>)]
    fn call_flat(&mut self, env: &mut Env<'_>, thread: ThreadId, flat: Flat) -> Result<(), End> {
        let Flat { dll, name, args, back, keep } = flat;
        let entry = match self.guest_entry(dll.name(), &crate::pe::Symbol::Name(name.to_owned()))? {
            Some(at) => at,
            None => match self.core.leaves.find(dll, name) {
                Some(api) => self.gate_address(GateTarget::Api(api)).ok_or(state("32 ビットの関数の入口"))?,
                None => return Err(End::Unsupported(Unsupported::Import { module: dll.name().to_owned(), symbol: name.to_owned() })),
            },
        };
        let ret = self.gate_address(GateTarget::Segmented).ok_or(state("16 ビットへ戻る入口"))?;
        let esp = self.flat_stack(thread)?;
        let mut top = esp;
        let mut scratch = Vec::new();
        let mut words = vec![ret];
        for arg in args {
            top = match arg {
                Arg::Value(value) => {
                    words.push(value);
                    continue;
                }
                Arg::Bytes(bytes) => self.place_flat(env, top, &bytes)?,
                Arg::Linked { mut bytes, then } => {
                    let linked = self.place_flat(env, top, &then)?;
                    bytes.extend_from_slice(&linked.to_le_bytes());
                    self.place_flat(env, linked, &bytes)?
                }
            };
            scratch.push(Va::new(top));
            words.push(top);
        }
        self.task(thread)?.levels.push(Level::Flat { back, keep, scratch, esp });
        self.enter_flat(env, thread, entry, (top, &words))
    }

    /// 32 ビットの関数が `value` を返して、16 ビットへ戻る入口に来た。
    ///
    /// # 契約
    /// - 拒む: 呼んでいないのに来たか、書き戻せなければ `End`
    /// - 後: 値を DX:AX に入れて、呼んだ所の後から 16 ビットの形で走る @test(sake::win16 a_task_starts_with_its_registers)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 書き戻しの途中で止まる
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32) -> Result<(), End>)]
    pub(in crate::win) fn resume16(&mut self, env: &mut Env<'_>, thread: ThreadId, value: u32) -> Result<(), End> {
        let Some(Level::Flat { back, keep, scratch, esp }) = self.task(thread)?.levels.pop() else { return Err(state("32 ビットの関数を呼んでいない")) };
        self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu.set_reg(Reg::Esp, esp);
        let returned = Returned { value, keep, scratch };
        if let AfterFlat::ClassStyle(api) = back {
            let flat = super::thunk::release(self, env, api, returned.value, &returned.keep)?;
            return self.call_flat(env, thread, flat);
        }
        let value = match back {
            AfterFlat::ClassStyle(_) => return Err(state("クラスの形の受け取り方")),
            AfterFlat::Plain => returned.value,
            AfterFlat::Window => u32::from(self.narrow_handle(returned.value)?),
            AfterFlat::Procedure => self.far_procedure(returned.value)?,
            AfterFlat::Instance => self.narrow_instance(returned.value)?,
            AfterFlat::Defaulted => super::user::defaulted_back(self, env, &returned)?,
            AfterFlat::Message => super::user::message_back(self, env, &returned)?,
            AfterFlat::Object => super::gdi::object_back(self, env, &returned)?,
            AfterFlat::Extent => super::gdi::extent_back(self, env, &returned)?,
            AfterFlat::Metrics => super::gdi::metrics_back(self, env, &returned)?,
            AfterFlat::Thunk(api) => match api.call {
                Call::Thunk { answer, .. } => super::thunk::back(self, env, api, answer, &returned)?,
                Call::Own(_) => return Err(state("表に無い受け取り方")),
            },
        };
        self.returned16(env, thread, value)
    }

    /// 32 ビットの側が 16 ビットの手続き `procedure` を呼んだ。
    ///
    /// # 契約
    /// - 拒む: 変えられない引数、書けないスタック、kome の失敗なら `End`
    /// - 後: 引数と写しを 16 ビットのスタックに積み、AX に自動データを入れて手続きの頭へ移る @test(sake::win16gui a_window_procedure_sees_narrow_messages)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 積む途中で止まる
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, Procedure) -> Result<(), End>)]
    pub(in crate::win) fn procedure16(&mut self, env: &mut Env<'_>, thread: ThreadId, procedure: Procedure) -> Result<(), End> {
        let Procedure { kind, far } = procedure;
        let esp = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu.reg(Reg::Esp);
        let mut frame = [[0u8; 4]; 5];
        abi::read_into(self.core.process, env, Va::new(esp), frame.as_flattened_mut()).or_fault()?.map_err(|_| state("呼び戻しの引数"))?;
        let [ret, a, b, c, d] = frame.map(u32::from_le_bytes);
        let frame = Frame { ret, esp: esp.wrapping_add(20) };
        let cpu = self.task(thread)?.cpu;
        let Narrow { hwnd, message, word, last, copies, answer, keep } = match kind {
            ProcedureKind::Window | ProcedureKind::Dialog => message::narrow_call(self, env, [a, b, c, d])?,
        };
        let mut sp = low_word(cpu.cpu.reg(Reg::Esp));
        let base = cpu.segments.ss.base;
        let ss = cpu.segments.ss.selector;
        let mut scratch = Vec::new();
        let mut fars = Vec::new();
        for copy in copies {
            let mut bytes = copy.bytes;
            for (at, of) in copy.links {
                let far: u32 = *fars.get(of).ok_or(state("写しの中の番地"))?;
                bytes.get_mut(at..at.saturating_add(4)).ok_or(state("写しの中の番地"))?.copy_from_slice(&far.to_le_bytes());
            }
            sp = pushed_even(Moved { sp, bytes: u32::try_from(bytes.len()).map_err(|_| state("写しの長さ"))? });
            let at = Va::new(far::linear(Linear { base, offset: sp }));
            abi::write_bytes(self.core.process, env, at, &bytes).or_fault()?.map_err(|_| outside())?;
            scratch.push(at);
            fars.push(FarPointer { selector: ss, offset: u16::try_from(sp).map_err(|_| state("16 ビットのスタックの位置"))? }.to_u32());
        }
        // 引数は書いた順に積み、最後に戻り先を積む。長い値は上位が高い番地。
        let gate = self.win16.running()?.gate.get();
        let last = match last {
            Last::Value(value) => value,
            Last::Copy => fars.last().copied().ok_or(state("写しの番地"))?,
        };
        let back = FarPointer { selector: gate, offset: u16::try_from(PROCEDURE_RETURN).map_err(|_| state("手続きの戻り先"))? }.to_u32();
        let stack = [&back.to_le_bytes()[..], &last.to_le_bytes(), &word.to_le_bytes(), &message.to_le_bytes(), &hwnd.to_le_bytes()].concat();
        sp = pushed(Moved { sp, bytes: u32::try_from(stack.len()).map_err(|_| state("引数の長さ"))? });
        abi::write_bytes(self.core.process, env, Va::new(far::linear(Linear { base, offset: sp })), &stack).or_fault()?.map_err(|_| outside())?;
        let FarPointer { selector, offset } = FarPointer::from_u32(far);
        let segment = loaded(SegReg::Cs, selector, self.descriptor(selector));
        let Ok(segment) = segment else { return self.raise(env, thread, violation(ret, far, Touch::Execute)) };
        let task = self.task(thread)?;
        let data = task.data;
        task.levels.push(Level::Procedure { answer, keep, scratch, frame, cpu: Box::new(cpu), kind });
        task.cpu.segments.cs = segment;
        task.cpu.cpu.eip = u32::from(offset);
        task.cpu.cpu.set_reg(Reg::Esp, sp);
        // 公開した関数の頭は、AX で受け取った自動データを DS へ入れる。
        task.cpu.cpu.set_reg(Reg::Eax, u32::from(data));
        env.kernel.continue_thread(thread)?;
        Ok(())
    }

    /// 16 ビットの手続きが戻った。
    ///
    /// # 契約
    /// - 拒む: 呼んでいないのに来たか、書き戻せなければ `End`
    /// - 後: 呼ぶ前の 16 ビットの状態に戻し、値を 32 ビットの呼び出し元へ返す @test(sake::win16gui a_window_procedure_sees_narrow_messages)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 書き戻しの途中で止まる
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId) -> Result<(), End>)]
    fn procedure_returned(&mut self, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
        let task = self.task(thread)?;
        let answered = Answered { ax: task.cpu.cpu.reg(Reg::Eax), dx: task.cpu.cpu.reg(Reg::Edx) };
        let Some(Level::Procedure { answer, keep, scratch, frame, cpu, kind }) = task.levels.pop() else { return Err(state("16 ビットの手続きを呼んでいない")) };
        let value = match kind {
            ProcedureKind::Window => answered.long(),
            ProcedureKind::Dialog => answered.word(),
        };
        task.cpu = *cpu;
        let returned = Returned { value, keep, scratch };
        let value = match answer {
            Settle::Unchanged => value,
            Settle::Handle => self.wide_handle(value),
            Settle::Written => message::written_back(self, env, &returned)?,
            Settle::Filled => message::filled_back(self, env, &returned)?,
        };
        self.resume(env, thread, frame, value)
    }

    /// DX:AX を `value` にして、スレッドを実行待ちへ戻す。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: AX が下位、DX が上位 @test(sake::win16 the_local_heap_keeps_its_bytes)
    /// - 変える: self, env
    /// - 失敗: 変えうる self — レジスタを決めた後で止まる
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32) -> Result<(), End>)]
    fn returned16(&mut self, env: &mut Env<'_>, thread: ThreadId, value: u32) -> Result<(), End> {
        let cpu = &mut self.task(thread)?.cpu.cpu;
        let FarPointer { selector: high, offset: low } = FarPointer::from_u32(value);
        for (reg, word) in [(Reg::Eax, low), (Reg::Edx, high)] {
            let value = with_low_word(LowWord { register: cpu.reg(reg), word });
            cpu.set_reg(reg, value);
        }
        env.kernel.continue_thread(thread)?;
        Ok(())
    }
}

/// 32 ビットの側から呼べる 16 ビットの手続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::win) struct Procedure {
    #[save(1)]
    pub(super) kind: ProcedureKind,
    /// far の番地。
    #[save(2)]
    pub(super) far: u32,
}

/// 手続きの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum ProcedureKind {
    /// ウィンドウの手続き。
    #[save(1)]
    Window,
    /// ダイアログの手続き (答えは AX の BOOL)。
    #[save(2)]
    Dialog,
}
