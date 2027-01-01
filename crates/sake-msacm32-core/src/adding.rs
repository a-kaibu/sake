//! 駆動部を足すことと外すこと (acmDriverAddA/W・acmDriverRemove)。知らせは駆動部の手順を頼む。決まりは Windows 実機
//! (guest/acmuser.golden) で測った。

use sake_winapi::encoding::Encoding;
use sake_winapi::args::{AcmHandle, Flags, Hinstance, Number};
use sake_winapi::error::WinError;
use sake_winapi::portable::{HandleOut, LongPtr};
use sake_winapi::step::{Answer, Halt, Step};

use crate::answers::{INVALFLAG, INVALHANDLE, INVALPARAM, NODRIVER};
use crate::builtin::Place;
use crate::cases::Msacm32Case;
use crate::driven::{Call, Drive, Driven, Turn, View, put};
use crate::drivers;
use crate::host::{Object, add_kind, addable};
use crate::script::Whom;
use crate::visit::MOST_GLOBALS;

#[cfg(test)]
mod tests;

/// 足し方の種類 (旗の下の三ビット) と、全てのプロセスの駆動部の旗 (ACM_DRIVERADDF_GLOBAL)。
const ADD_NAME: u32 = 1;
const ADD_UNKNOWN: u32 = 2;
const ADD_FUNCTION: u32 = 3;
const ADD_NOTIFY: u32 = 4;
const ADD_GLOBAL: u32 = 8;
/// 同じ手続きを既に足した答え (MMSYSERR_ERROR)。
const ERROR: u32 = 1;
/// 駆動部を使っている間に外した答え (MMSYSERR_ALLOCATED)。
const ALLOCATED: u32 = 4;

/// 最後のエラーを 0 にする答え。
const fn quiet(value: u32) -> Result<Turn, Halt> {
    Ok(Step::Done(Answer::fail(WinError::SUCCESS, value)))
}

/// acmDriverAddA。手続きで足す駆動部には文字列の引数が無い。
///
/// # 契約
/// - 後: 出力先が NULL なら MMSYSERR_INVALPARAM、知らない旗は MMSYSERR_INVALFLAG (どちらも他を変えない)。他は出力先を NULL に、最後のエラーを 0 にし、NULL の名前は MMSYSERR_NODRIVER、NULL のウィンドウは MMSYSERR_INVALHANDLE、手続きか HINSTANCE が NULL か順位が 0 でなければ MMSYSERR_INVALPARAM、同じ手続きを既に足していれば MMSYSERR_ERROR、他は足す手順を頼む。名前で足すこと、ウィンドウへの知らせ、決まりの無い種類の 2、三つ目の全てのプロセスの駆動部は扱わない @test(prop_the_driver_additions_answer_for_any_arguments) @test(sake::guests acmuser::the_default_host_matches_windows)
pub type AddA = Driven<AddCall<false>>;

/// acmDriverAddW。
///
/// # 契約
/// - 後: [`AddA`] と同じ @test(prop_the_driver_additions_answer_for_any_arguments) @test(sake::guests acmuser::the_default_host_matches_windows)
pub type AddW = Driven<AddCall<true>>;

/// [`AddA`] と [`AddW`] の中身。`WIDE` は UTF-16 の関数。
pub enum AddCall<const WIDE: bool> {}

impl<const WIDE: bool> Call for AddCall<WIDE> {
    type State<'a> = View<'a>;
    type Args = (HandleOut, Hinstance, LongPtr, Number, Flags);

    fn start(mut view: View<'_>, (out, instance, lparam, priority, flags): Self::Args) -> Result<Turn, Halt> {
        if out.at().get() == 0 {
            return Ok(Step::Done(Answer::new(INVALPARAM)));
        }
        if !addable(flags.0) {
            return Ok(Step::Done(Answer::new(INVALFLAG)));
        }
        put(&mut view.guest, out.at(), &out.encoded(0))?;
        let handles = view.handles;
        handles.loaded = true;
        // 手続きの番地は 4 GiB より下にある。
        let procedure = u32::try_from(lparam.0).map_err(|_| Halt::Refused(Msacm32Case::UnmeasuredAdd.into()))?;
        match (add_kind(flags.0), procedure) {
            (ADD_FUNCTION, 1..) if instance.0 != 0 && priority.0 == 0 => {}
            (ADD_NAME, 0) => return quiet(NODRIVER),
            (ADD_NOTIFY, 0) => return quiet(INVALHANDLE),
            (ADD_NAME | ADD_NOTIFY | ADD_UNKNOWN, _) => return Err(Halt::Refused(Msacm32Case::UnmeasuredAdd.into())),
            _ => return quiet(INVALPARAM),
        }
        let global = flags.0 & ADD_GLOBAL != 0;
        if handles.added.values().any(|added| added.whom.procedure == procedure && added.global == global) {
            return quiet(ERROR);
        }
        if global && handles.globals.len() >= MOST_GLOBALS {
            return Err(Halt::Refused(Msacm32Case::CrowdedGlobals.into()));
        }
        let serial = handles.adds;
        let others = handles.everyone();
        let module = Object::Module.handle(serial).ok_or(Halt::Refused(Msacm32Case::DriversRunOut.into()))?;
        handles.adds = serial.saturating_add(1);
        let whom = Whom { procedure, module, owner: instance.0, instance: 0, width: out.width() };
        let kind = if WIDE { Encoding::Wide } else { Encoding::Ansi };
        Ok(Step::Ask(Drive(drivers::Operation::Add { serial, whom, global, others, out, kind }), ()))
    }
}

/// acmDriverRemove。
///
/// # 契約
/// - 後: 知らない駆動部は MMSYSERR_INVALHANDLE (駆動部の一覧を初めて使う呼び出しなら最後のエラーを 0 にする)、開いたままなら最後のエラーを 0 にして MMSYSERR_ALLOCATED、他は外す手順を頼み、全てのプロセスの駆動部を外せば他の駆動部へ知らせる。Windows に入っている駆動部を外すこと、全てのプロセスの駆動部が二つあるときにそれを外すこと、0 と 1 でない旗は扱わない @test(prop_the_driver_additions_answer_for_any_arguments) @test(sake::guests acmuser::the_default_host_matches_windows)
pub type Remove = Driven<RemoveCall>;

/// [`Remove`] の中身。
pub enum RemoveCall {}

impl Call for RemoveCall {
    type State<'a> = View<'a>;
    type Args = (AcmHandle, Flags);

    fn start(view: View<'_>, (handle, flags): Self::Args) -> Result<Turn, Halt> {
        if Place::listed(handle.0).is_some() {
            return Err(Halt::Refused(Msacm32Case::RemovedBuiltIn.into()));
        }
        let handles = view.handles;
        let found = handles.own_listed(handle.0).and_then(|serial| handles.added.get(&serial).map(|added| (serial, added.whom, added.global)));
        let Some((serial, whom, global)) = found else {
            // 駆動部の一覧を初めて使うので、断る前に最後のエラーが 0 になる。
            let first = !std::mem::replace(&mut handles.loaded, true);
            return if first { quiet(INVALHANDLE) } else { Ok(Step::Done(Answer::new(INVALHANDLE))) };
        };
        if flags.0 > 1 {
            return Err(Halt::Refused(Msacm32Case::UnmeasuredRemove.into()));
        }
        if handles.opened_own.values().any(|open| open.serial == serial) || handles.flows.values().any(|flow| flow.begun.serial == serial) {
            return quiet(ALLOCATED);
        }
        if global && handles.globals.len() >= MOST_GLOBALS {
            return Err(Halt::Refused(Msacm32Case::CrowdedGlobals.into()));
        }
        let others = global.then(|| handles.everyone().into_iter().filter(|other| *other != whom).collect());
        Ok(Step::Ask(Drive(drivers::Operation::Remove { serial, whom, others }), ()))
    }
}
