//! 32 ビットの関数からの戻りと、16 ビットの手続きの呼び出しと戻り。

use sake::end::{End, Touch, Violation};
use sake::guest::Va;
use sake::win::api::Dll::User32;
use sake::win::ctx::Ctx;
use sake::win::win16::{Win16, needs};
use sake::win::{state, violation};
use sake_cpu::Reg;
use sake_cpu::segmented::SegReg;
use sake_win16::far::FarPointer;
use sake_win16::message::{Wide, submenu_of};
use sake_win16::registers::Answered;
use sake_win16_core::segment::loaded;
use sake_win16_core::stack::{Arg, Entered, Stack16};
use sake_win16_core::system::{AfterFlat, Caller, Level, Procedure, ProcedureKind, Settle};

use super::{Flat, PROCEDURE_RETURN, Returned, answered, call_flat, go_on, thunked};
use crate::message::{self, Narrow};
use crate::{gdi, guest, thunk, user, window};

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
        AfterFlat::Handle => u32::from(guest::narrow(ctx, returned.value)?),
        AfterFlat::Procedure => window::far_procedure(ctx, returned.value)?,
        AfterFlat::Instance => window::narrow_instance(ctx, returned.value)?,
        AfterFlat::Submenu(target) => return procedure_with(ctx, target, Some(returned.value)),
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
pub(crate) fn procedure(ctx: &mut Ctx<'_, '_, Win16>, target: Procedure) -> Result<(), End> {
    procedure_with(ctx, target, None)
}

/// [`procedure`] の続き。`popup` は、サブメニューを選んだ知らせなら GetSubMenu の答え。無ければ、その知らせは先に GetSubMenu を呼ぶ。
/// 呼んでいる間も、呼び戻しの引数は 32 ビットのスタックに残る。
///
/// # 契約
/// - 拒む: [`procedure`] と同じ
/// - 後: [`procedure`] と同じ @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, Procedure, Option<u32>) -> Result<(), End>)]
fn procedure_with(ctx: &mut Ctx<'_, '_, Win16>, target: Procedure, popup: Option<u32>) -> Result<(), End> {
    let Procedure { kind, far } = target;
    let esp = needs::flat_stack(ctx)?;
    let frame: [u8; 20] = guest::array(ctx, Va::new(esp))?;
    let [ret, hwnd, message, word, long] = sake_win16_core::records::words(&frame)[..] else { return Err(state("呼び戻しの引数")) };
    if let Some(at) = submenu_of(Wide { message, word, long }) {
        let Some(popup) = popup else {
            let args = vec![Arg::Value(at.menu), Arg::Value(u32::from(at.position))];
            return call_flat(ctx, Flat { dll: User32, name: "GetSubMenu", args, back: AfterFlat::Submenu(target), keep: Vec::new() });
        };
        ctx.dll_mut().running()?.handles.note_popup(at, popup);
    }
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
pub(super) fn procedure_returned(ctx: &mut Ctx<'_, '_, Win16>) -> Result<(), End> {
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
