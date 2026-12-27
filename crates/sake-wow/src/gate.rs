//! 16 ビットの入口・割り込み・例外で止まった後の処理。

use sake::end::{Detail, End, Exception, Touch, Unsupported, Violation};
use sake::guest::Va;
use sake::win::api::Dll;
use sake::win::ctx::Ctx;
use sake::win::env::abi::{self, Guest};
use sake::win::error::{STATUS_ILLEGAL_INSTRUCTION, STATUS_INTEGER_DIVIDE_BY_ZERO};
use sake::win::leaf::Requests;
use sake::win::win16::{Win16, needs};
use sake::win::{access_violation, state, violation};
use sake_cpu::Reg;
use sake_cpu::segmented::exec::Stop;
use sake_cpu::segmented::{Exception as Fault, SegReg};
use sake_win16::far::FarPointer;
use sake_win16::registers::Answered;
use sake_win16_core::segment::loaded;
use sake_win16_core::stack::{Arg, Called, Entered, Stack16};
use sake_win16_core::system::{AfterFlat, Caller, Entry, Level, Procedure, ProcedureKind, Row, Settle};

use crate::guest;
use crate::message::{self, Narrow};
use crate::thunk::{self, Outcome, Param};
use crate::{gdi, kernel, user, window};

/// 一つの呼び出し。
#[derive(Debug)]
pub(crate) struct Call16 {
    /// 引数 (書いた順)。
    pub(crate) args: Vec<u32>,
    /// 引数の後ろの、スタックの番地 (C の規約の可変個の引数)。
    pub(crate) rest: Va,
}

impl Call16 {
    /// ただ一つの引数。
    ///
    /// # 契約
    /// - 拒む: 引数の数が一つでなければ `End`
    /// - 後: その引数 @test(sake::win16 the_local_heap_keeps_its_bytes)
    pub(crate) fn only(&self) -> Result<u32, End> {
        let [value] = self.args[..] else { return Err(state("引数の数")) };
        Ok(value)
    }
}

/// 関数の答え。
#[derive(Debug)]
pub(crate) enum Reply16 {
    /// AX (と DX) に値を返す。
    Return(u32),
    /// レジスタは処理が決めた。
    Keep,
    /// 32 ビットの関数を呼ぶ。
    Flat(Flat),
    /// スレッドをこの終了コードで終える。
    End(u32),
}

/// 32 ビットの関数の呼び出し。
#[derive(Debug)]
pub(crate) struct Flat {
    /// 関数の DLL。
    pub(crate) dll: Dll,
    /// 関数の名前。
    pub(crate) name: &'static str,
    /// 引数。
    pub(crate) args: Vec<Arg>,
    /// 値の受け取り方。
    pub(crate) back: AfterFlat,
    /// 受け取るときに要る、16 ビットの引数。
    pub(crate) keep: Vec<u32>,
}

/// 呼んだ関数が戻ったときの、受け取るもの。
#[derive(Debug)]
pub(crate) struct Returned {
    /// 関数の値。
    pub(crate) value: u32,
    /// 呼ぶときに取っておいた引数。
    pub(crate) keep: Vec<u32>,
    /// 写しの番地。
    pub(crate) scratch: Vec<Va>,
}

/// 処理の関数。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Handler16(pub(crate) fn(&mut Ctx<'_, '_, Win16>, &Call16) -> Result<Reply16, End>);

/// 16 ビットの関数。
#[derive(Debug)]
pub(crate) struct Api16 {
    /// モジュール (大文字)。
    pub(crate) module: &'static str,
    /// 名前 (大文字)。
    pub(crate) name: &'static str,
    /// 引数 (書いた順)。
    pub(crate) params: &'static [Param],
    /// 作り。
    pub(crate) call: Call,
}

/// 関数の作り。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Call {
    /// 専用の処理。
    Own(Handler16),
    /// 引数の幅を変えて 32 ビットの関数を呼ぶ。
    Thunk {
        /// 関数の DLL。
        dll: Dll,
        /// 関数の名前。
        name: &'static str,
        /// 答えの種類。
        answer: Outcome,
    },
}

/// 引数の幅を変えて呼ぶ関数の行。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Thunked {
    /// 番号と名前の表の行。
    pub(crate) row: Row,
    /// 引数。
    pub(crate) params: &'static [Param],
    /// 32 ビットの関数の DLL。
    pub(crate) dll: Dll,
    /// 32 ビットの関数の名前。
    pub(crate) name: &'static str,
    /// 答えの種類。
    pub(crate) answer: Outcome,
}

/// 16 ビットの手続きの戻り先の位置。
const PROCEDURE_RETURN: u16 = 0xFFFC;

/// 行 `row` の関数。
fn found(row: Row) -> Result<&'static Api16, End> {
    kernel::find(row.module(), row.name()).ok_or(state("実装している関数の表に無い入口"))
}

/// 引数の幅を変えて呼ぶ関数の行 `row`。
fn thunked(row: Row) -> Result<Thunked, End> {
    let api = found(row)?;
    match api.call {
        Call::Thunk { dll, name, answer } => Ok(Thunked { row, params: api.params, dll, name, answer }),
        Call::Own(_) => Err(state("表に無い受け取り方")),
    }
}

/// 16 ビットの形で走っていたタスクが `stop` で止まった。
///
/// # 契約
/// - 拒む: 実装していない関数・割り込み・命令、関数の失敗なら `End`
/// - 後: 入口なら関数を、例外なら 32 ビットの形の例外を処理する @test(sake::win16 what_is_not_listed_is_named) @test(sake::win16 a_task_starts_with_its_registers)
#[flux_rs::spec(fn(&mut Ctx<Win16>, Requests, Stop) -> Result<(), End>)]
pub(crate) fn stopped(ctx: &mut Ctx<'_, '_, Win16>, requests: Requests<'_, '_>, stop: Stop) -> Result<(), End> {
    let cpu = guest::task(ctx)?.cpu;
    let eip = sake_win16::far::linear(sake_win16::far::Linear { base: cpu.segments.cs.base, offset: cpu.cpu.eip });
    match stop {
        Stop::Gate(offset) if offset == u32::from(PROCEDURE_RETURN) => procedure_returned(ctx),
        Stop::Gate(offset) => entered(ctx, requests, offset),
        Stop::Interrupt(0x21) => {
            let reply = kernel::dos(ctx)?;
            replied(ctx, requests, reply)
        }
        Stop::Interrupt(vector) => Err(End::Unsupported(Unsupported::Interrupt(vector))),
        Stop::Memory(fault) => faulted(ctx, access_violation(eip, fault)),
        Stop::Exception(fault) => {
            let plain = |code| Exception { code, eip, detail: Detail::Plain };
            let exception = match fault {
                Fault::Divide(_) => plain(STATUS_INTEGER_DIVIDE_BY_ZERO),
                Fault::InvalidOpcode => plain(STATUS_ILLEGAL_INSTRUCTION),
                Fault::Bound | Fault::NotPresent(_) | Fault::Stack(_) | Fault::Protection(_) | Fault::Float(_) | Fault::Simd(_) => violation(eip, Violation { addr: u32::MAX, access: Touch::Read }),
            };
            faulted(ctx, exception)
        }
        Stop::Unsupported(unsupported) => Err(End::Unsupported(Unsupported::instruction(eip, &unsupported.bytes, unsupported.len))),
        Stop::Budget | Stop::SingleStep | Stop::Halt | Stop::TimeStamp => Err(state("16 ビットの形で起きない止まり方")),
    }
}

/// タスクの例外を、32 ビットの形で配る。
#[flux_rs::spec(fn(&mut Ctx<Win16>, Exception) -> Result<(), End>)]
fn faulted(ctx: &mut Ctx<'_, '_, Win16>, exception: Exception) -> Result<(), End> {
    guest::task(ctx)?.levels.push(Level::Leaving);
    needs::raise(ctx, exception)
}

/// タスクを実行待ちに戻す。
#[flux_rs::spec(fn(&mut Ctx<Win16>) -> Result<(), End>)]
fn go_on(ctx: &mut Ctx<'_, '_, Win16>) -> Result<(), End> {
    let thread = ctx.thread();
    ctx.env().kernel.continue_thread(thread)?;
    Ok(())
}

/// 入口のセグメントの `offset` へ来た。スタックの引数を読んで、関数を処理する。
///
/// # 契約
/// - 拒む: 実装していない関数、関数の失敗なら `End`
/// - 後: 戻り先へ戻してから関数を処理する。入口でない所と、読めないスタックは例外 @test(sake::win16 the_local_heap_keeps_its_bytes) @test(sake::win16 what_is_not_listed_is_named)
#[flux_rs::spec(fn(&mut Ctx<Win16>, Requests, u32) -> Result<(), End>)]
fn entered(ctx: &mut Ctx<'_, '_, Win16>, requests: Requests<'_, '_>, offset: u32) -> Result<(), End> {
    let system = ctx.dll_mut().running()?;
    let gate = system.gate.get();
    let (row, forwarded) = match system.entry(offset) {
        Some(Entry::Api(row)) => (*row, None),
        // 受け取った番地を直に呼んだら、その手続きに CallWindowProc するのと同じ。
        Some(Entry::Procedure32(_)) => (window::call_row()?, Some(FarPointer { selector: gate, offset: u16::try_from(offset).map_err(|_| state("入口の位置"))? }.to_u32())),
        Some(Entry::Missing { module, symbol }) => return Err(End::Unsupported(Unsupported::Import { module: module.clone(), symbol: symbol.clone() })),
        None => return faulted(ctx, violation(offset, Violation { addr: offset, access: Touch::Execute })),
    };
    let api = found(row)?;
    let params = match (forwarded, api.params.split_first()) {
        (Some(_), Some((_, rest))) => rest,
        (_, _) => api.params,
    };
    let (at, sp) = {
        let task = guest::task(ctx)?;
        (task.stacked(task.top()), task.top())
    };
    let widths: Vec<usize> = params.iter().map(|param| param.len()).collect();
    let mut frame = vec![0u8; Called::room(&widths)];
    let process = ctx.process();
    if let Err(fault) = abi::read_into(process, ctx.env(), at, &mut frame).or_fault()? {
        return faulted(ctx, access_violation(at.get(), fault));
    }
    let Called { ret, args, sp } = Called::read(sp, &frame, &widths).ok_or(state("引数"))?;
    // 戻り先は、関数の処理の前に読み込む (関数が別の所を呼び戻しても、戻る所はこの呼び出しのもの)。
    let descriptor = ctx.dll_mut().running()?.selectors.find(ret.selector);
    let Ok(segment) = loaded(SegReg::Cs, ret.selector, descriptor) else { return faulted(ctx, violation(at.get(), Violation { addr: u32::from(ret.selector), access: Touch::Execute })) };
    let task = guest::task(ctx)?;
    task.cpu.segments.cs = segment;
    task.cpu.cpu.eip = u32::from(ret.offset);
    task.cpu.cpu.set_reg(Reg::Esp, sp);
    let args = forwarded.into_iter().chain(args).collect();
    let call = Call16 { args, rest: task.stacked(sp) };
    let reply = match api.call {
        Call::Own(handler) => (handler.0)(ctx, &call)?,
        Call::Thunk { .. } => Reply16::Flat(thunk::begin(ctx, &thunked(row)?, &call.args)?),
    };
    replied(ctx, requests, reply)
}

/// 関数の答え `reply` の通りにタスクを続ける。
///
/// # 契約
/// - 拒む: 32 ビットの関数を呼べないか、スレッドを続けられなければ `End`
/// - 後: 値を返すか、32 ビットの関数へ移るか、スレッドを終える @test(sake::win16 the_local_heap_keeps_its_bytes) @test(sake::win16 a_task_starts_with_its_registers)
#[flux_rs::spec(fn(&mut Ctx<Win16>, Requests, Reply16) -> Result<(), End>)]
fn replied(ctx: &mut Ctx<'_, '_, Win16>, requests: Requests<'_, '_>, reply: Reply16) -> Result<(), End> {
    match reply {
        Reply16::Return(value) => answered(ctx, value),
        Reply16::Keep => go_on(ctx),
        Reply16::Flat(flat) => call_flat(ctx, flat),
        Reply16::End(code) => needs::end_task(ctx, requests, code),
    }
}

/// 32 ビットの関数を呼ぶ。
///
/// # 契約
/// - 拒む: 実装していない関数か、呼べなければ `End`
/// - 後: タスクの一番内側を、受け取り方を覚えた 32 ビットの関数にする @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, Flat) -> Result<(), End>)]
fn call_flat(ctx: &mut Ctx<'_, '_, Win16>, flat: Flat) -> Result<(), End> {
    let Flat { dll, name, args, back, keep } = flat;
    let needs::Entered { scratch, esp } = needs::enter_flat(ctx, dll, name, args)?;
    guest::task(ctx)?.levels.push(Level::Flat { back, keep, scratch, esp });
    Ok(())
}

/// 関数の値 `value` を DX:AX に置いて、タスクを続ける。
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32) -> Result<(), End>)]
fn answered(ctx: &mut Ctx<'_, '_, Win16>, value: u32) -> Result<(), End> {
    guest::task(ctx)?.answer(value);
    go_on(ctx)
}

/// 呼んだ 32 ビットの関数が `value` を返した。
///
/// # 契約
/// - 拒む: 32 ビットの関数を呼んでいないか、写しを読めなければ `End`
/// - 後: 受け取り方の通りに変えた値を 16 ビットの側へ返す @test(sake::win16gui a_window_procedure_sees_narrow_messages) @test(sake::win16 a_task_starts_with_its_registers)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32) -> Result<(), End>)]
pub(crate) fn resumed(ctx: &mut Ctx<'_, '_, Win16>, value: u32) -> Result<(), End> {
    let Some(Level::Flat { back, keep, scratch, esp }) = guest::task(ctx)?.levels.pop() else { return Err(state("32 ビットの関数を呼んでいない")) };
    needs::leave_flat(ctx, esp)?;
    let returned = Returned { value, keep, scratch };
    let value = match back {
        AfterFlat::ClassStyle(row) => {
            let flat = thunk::release(ctx, &thunked(row)?, returned.value, &returned.keep)?;
            return call_flat(ctx, flat);
        }
        AfterFlat::Plain => returned.value,
        AfterFlat::Window => u32::from(guest::narrow(ctx, returned.value)?),
        AfterFlat::Procedure => window::far_procedure(ctx, returned.value)?,
        AfterFlat::Instance => window::narrow_instance(ctx, returned.value)?,
        AfterFlat::Defaulted => user::defaulted_back(ctx, &returned)?,
        AfterFlat::Message => user::message_back(ctx, &returned)?,
        AfterFlat::Object => gdi::object_back(ctx, &returned)?,
        AfterFlat::Extent => gdi::extent_back(ctx, &returned)?,
        AfterFlat::Metrics => gdi::metrics_back(ctx, &returned)?,
        AfterFlat::Thunk(row) => thunk::back(ctx, &thunked(row)?, &returned)?,
    };
    answered(ctx, value)
}

/// 32 ビットの側が 16 ビットの手続き `procedure` を呼んだ。引数を縮めて、16 ビットの形で手続きの頭へ移る。
///
/// # 契約
/// - 拒む: 表に無い形のメッセージ、指す所を読めないか、スタックに置けなければ `End`
/// - 後: 構造体と文字列は 16 ビットのスタックの写しになる。手続きの番地が使えなければ例外 @test(sake::win16gui a_window_procedure_sees_narrow_messages) @test(sake::win16gui a_dialog_box_runs_its_procedure)
#[flux_rs::spec(fn(&mut Ctx<Win16>, Procedure) -> Result<(), End>)]
pub(crate) fn procedure(ctx: &mut Ctx<'_, '_, Win16>, Procedure { kind, far }: Procedure) -> Result<(), End> {
    let esp = needs::flat_stack(ctx)?;
    let frame: [u8; 20] = guest::array(ctx, Va::new(esp))?;
    let [ret, hwnd, message, word, long] = sake_win16_core::records::words(&frame)[..] else { return Err(state("呼び戻しの引数")) };
    let caller = Caller { ret, esp: Va::new(esp).wrapping_add(20).get() };
    let Narrow { message, copies, answer, keep } = message::narrow_call(ctx, [hwnd, message, word, long])?;
    let system = ctx.dll_mut().running()?;
    let gate = system.gate.get();
    let FarPointer { selector, offset } = FarPointer::from_u32(far);
    let segment = loaded(SegReg::Cs, selector, system.selectors.find(selector));
    let task_now = guest::task(ctx)?;
    let cpu = task_now.cpu;
    let stack = Stack16 { selector: cpu.segments.ss.selector, base: cpu.segments.ss.base, sp: task_now.top() };
    let entered = Entered::new(stack, copies, &message, FarPointer { selector: gate, offset: PROCEDURE_RETURN }).ok_or(state("16 ビットのスタックの位置"))?;
    guest::put_all(ctx, &entered.writes)?;
    let Ok(segment) = segment else { return needs::raise(ctx, violation(ret, Violation { addr: far, access: Touch::Execute })) };
    let task = guest::task(ctx)?;
    task.levels.push(Level::Procedure { answer, keep, scratch: entered.scratch, frame: caller, cpu: Box::new(cpu), kind });
    task.cpu.segments.cs = segment;
    task.cpu.cpu.eip = u32::from(offset);
    task.cpu.cpu.set_reg(Reg::Esp, entered.sp);
    // 公開した関数の頭は、AX で受け取った自動データを DS へ入れる。
    task.cpu.cpu.set_reg(Reg::Eax, u32::from(task.data));
    go_on(ctx)
}

/// 16 ビットの手続きが戻った。答えを 32 ビットの呼び出し元へ返す。
///
/// # 契約
/// - 拒む: 手続きを呼んでいないか、写しを読めなければ `End`
/// - 後: ウィンドウの手続きの答えは DX:AX、ダイアログの手続きは AX @test(sake::win16gui a_window_procedure_sees_narrow_messages) @test(sake::win16gui a_dialog_box_runs_its_procedure)
#[flux_rs::spec(fn(&mut Ctx<Win16>) -> Result<(), End>)]
fn procedure_returned(ctx: &mut Ctx<'_, '_, Win16>) -> Result<(), End> {
    let task = guest::task(ctx)?;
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
        Settle::Handle => guest::wide(ctx, value)?,
        Settle::Written => message::written_back(ctx, &returned)?,
        Settle::Filled => message::filled_back(ctx, &returned)?,
    };
    needs::resume(ctx, frame, value)
}
