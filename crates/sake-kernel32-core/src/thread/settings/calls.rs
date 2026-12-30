//! プロセスとスレッドの、覚えて答えるだけの設定 (kernel32 のエラーモード・優先度の種類・優先度の上げ方・スタックの保証・
//! 電源の要求)。
//!
//! 測った規則 (guest/procthr.golden):
//! - プロセスのエラーモードはどのビットも覚える。SEM_NOALIGNMENTFAULTEXCEPT (4) は一度立てると降りない。スレッドのエラーモードは
//!   0x8003 の中のビットだけで、他を含めば ERROR_INVALID_PARAMETER で何も変えない。
//! - スレッドのスタックの保証は、ページに切り上げた大きさが前より大きいときだけ増える。0 は問うだけ。
//! - 電源の要求は、ES_CONTINUOUS を含むときだけ覚える。知らないビットを含めば 0 と ERROR_INVALID_PARAMETER。
//!
//! sake のスレッドの進め方と画面はこれらで変わらないので、設定は覚えて答えるだけ。

use sake_core::end::Broken;
use sake_winapi::args::{Bool32, Flags, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::{Habits, Settings};
use crate::cases::Kernel32Case;
use crate::handles::Object;
use crate::thread::access::{Asking, Held, granted, own_access, thread_id};
use crate::thread::frames::Select;
use crate::word::{FALSE, TRUE};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// SEM_NOALIGNMENTFAULTEXCEPT (一度立てると降りない)。
const NO_ALIGNMENT_FAULT: u32 = 4;

/// スレッドのエラーモードのビット (SEM_FAILCRITICALERRORS・SEM_NOGPFAULTERRORBOX・SEM_NOOPENFILEERRORBOX)。
const THREAD_MODES: u32 = 0x8003;

/// PROCESS_SET_INFORMATION。
pub const SET_INFORMATION: u32 = 0x200;

/// PROCESS_QUERY_INFORMATION か PROCESS_QUERY_LIMITED_INFORMATION。
pub const QUERY_ANY: u32 = 0x1400;

/// スレッドを問う権利のどちらか (THREAD_QUERY_INFORMATION・THREAD_QUERY_LIMITED_INFORMATION)。
const THREAD_QUERY_ANY: u32 = 0x840;
/// スレッドの設定を変える権利のどちらか (THREAD_SET_INFORMATION・THREAD_SET_LIMITED_INFORMATION)。
const THREAD_SET_ANY: u32 = 0x420;

/// 設定の関数の触る所。
pub trait Owners {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// ハンドル `handle` の指すもの。
    fn object(&self, handle: Handle) -> Option<Object>;

    /// プロセスの設定。
    fn settings(&mut self) -> &mut Settings;

    /// 呼んだスレッドの番号。
    ///
    /// # Errors
    /// 呼んだスレッドの状態が無い内部の障害。
    fn caller(&self) -> Result<u32, Halt>;

    /// 番号 `id` のスレッドの設定。
    fn habits(&mut self, id: u32) -> Option<&mut Habits>;

    /// 全てのスレッドの、優先度を上げないかどうかを `disabled` にする。
    fn set_boosts_disabled(&mut self, disabled: bool);

    /// 呼んだスレッドのスタックの範囲 (下と上)。
    ///
    /// # Errors
    /// 範囲を読めない。
    fn stack_span(&mut self) -> Result<(u32, u32), Halt>;
}

/// 扱わない使い方。
fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 無いはずの記録。
const fn lost(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// エラーモード `before` のプロセスに `asked` を置いた後のエラーモード。
///
/// # 契約
/// - 後: `asked` に、`before` の [`NO_ALIGNMENT_FAULT`] を残したもの @kani(process_error_modes)
const fn combined(before: u32, asked: u32) -> u32 {
    Select { flags: before, keep: NO_ALIGNMENT_FAULT, set: asked }.apply()
}

/// 呼んだスレッドの設定。
fn own(state: &mut dyn Owners) -> Result<&mut Habits, Halt> {
    let id = state.caller()?;
    state.habits(id).ok_or(lost("呼んだスレッドの記録が無い"))
}

/// プロセスのハンドルを、`right` の権利を確かめて使う。
fn process(state: &dyn Owners, handle: Handle, right: u32) -> Result<Result<(), WinError>, Halt> {
    Ok(own_access(handle, state.object(handle)).map_err(refused)?.and_then(|access: Held| granted(access, right)))
}

/// スレッドのハンドルの指すスレッドの番号。
fn thread(state: &dyn Owners, handle: Handle, right: u32) -> Result<Result<u32, WinError>, Halt> {
    thread_id(handle, state.object(handle), Asking { caller: state.caller()?, right }).map_err(refused)
}

/// `at` へ 32 ビットを書いて TRUE。
fn wrote(state: &mut dyn Owners, at: Va, value: u32) -> Result<Answer, Halt> {
    state.guest().write(at, &value.to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// `SetErrorMode(旗)`。
///
/// # 契約
/// - 後: エラーモードを [`combined`] の値にし、前の値を返す。最後のエラーは変えない (guest/procthr.golden の mode) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方と書けない出力先。
pub fn set_error_mode(state: &mut dyn Owners, (mode,): (Flags,)) -> Result<Answer, Halt> {
    let before = state.settings().error_mode;
    state.settings().error_mode = combined(before, mode.0);
    Ok(Answer::new(before))
}

/// `GetErrorMode()`。
///
/// # 契約
/// - 後: プロセスのエラーモード。最後のエラーは変えない @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方と書けない出力先。
pub fn get_error_mode(state: &mut dyn Owners, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(state.settings().error_mode))
}

/// `SetThreadErrorMode(旗, 前の旗の出力先)`。
///
/// # 契約
/// - 拒む: スレッドの記録が無ければ `End`。書けない出力先はアクセス違反の返事
/// - 後: [`THREAD_MODES`] の外のビットを含めば ERROR_INVALID_PARAMETER で FALSE (何も変えず書かない)。さもなければ呼んだスレッドの旗にし、出力先が NULL でなければ前の旗を書いて TRUE @test(sake::guests procthr::the_default_host_matches_windows)
/// - 失敗: 変えうる state — 旗を変えた後で書けない
///
/// # Errors
/// 扱わない使い方と書けない出力先。
pub fn set_thread_error_mode(state: &mut dyn Owners, (mode, old): (Flags, Va)) -> Result<Answer, Halt> {
    if mode.0 & !THREAD_MODES != 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let before = core::mem::replace(&mut own(state)?.error_mode, mode.0);
    if old.get() != 0 {
        state.guest().write(old, &before.to_le_bytes())?;
    }
    Ok(Answer::new(TRUE))
}

/// `GetThreadErrorMode()`。
///
/// # 契約
/// - 拒む: スレッドの記録が無ければ `End`
/// - 後: 呼んだスレッドのエラーモード。最後のエラーは変えない @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方と書けない出力先。
pub fn get_thread_error_mode(state: &mut dyn Owners, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(own(state)?.error_mode))
}

/// `SetProcessPriorityBoost(プロセス, 上げないか)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは `Unsupported`
/// - 後: 自分のプロセスと、今ある全てのスレッドの上げ方を `disabled` が 0 でないかにして TRUE。プロセスを変えられないハンドルは [`own_process`] のエラーで FALSE @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方と書けない出力先。
pub fn set_process_priority_boost(state: &mut dyn Owners, (handle, disabled): (Handle, Bool32)) -> Result<Answer, Halt> {
    if let Err(error) = process(state, handle, SET_INFORMATION)? {
        return Ok(Answer::fail(error, FALSE));
    }
    state.settings().boost_disabled = disabled.0 != 0;
    state.set_boosts_disabled(disabled.0 != 0);
    Ok(Answer::new(TRUE))
}

/// `GetProcessPriorityBoost(プロセス, 答えの出力先)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは `Unsupported`。書けない出力先はアクセス違反の返事
/// - 後: 自分のプロセスの優先度を上げないなら 1、上げるなら 0 を書いて TRUE。プロセスを問えないハンドルは [`own_process`] のエラーで FALSE (書かない) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方と書けない出力先。
pub fn get_process_priority_boost(state: &mut dyn Owners, (handle, out): (Handle, Va)) -> Result<Answer, Halt> {
    if let Err(error) = process(state, handle, QUERY_ANY)? {
        return Ok(Answer::fail(error, FALSE));
    }
    let disabled = u32::from(state.settings().boost_disabled);
    wrote(state, out, disabled)
}

/// `SetThreadPriorityBoost(スレッド, 上げないか)`。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルは `Unsupported`。スレッドの記録が無ければ `End`
/// - 後: そのスレッドの上げ方を `disabled` が 0 でないかにして TRUE。使えないハンドルは [`thread_id`] のエラーで FALSE @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方と書けない出力先。
pub fn set_thread_priority_boost(state: &mut dyn Owners, (handle, disabled): (Handle, Bool32)) -> Result<Answer, Halt> {
    let id = match thread(state, handle, THREAD_SET_ANY)? {
        Ok(id) => id,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    state.habits(id).ok_or(lost("優先度の上げ方を置くスレッドの記録が無い"))?.set_boost_disabled(disabled.0 != 0);
    Ok(Answer::new(TRUE))
}

/// `GetThreadPriorityBoost(スレッド, 答えの出力先)`。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルは `Unsupported`。スレッドの記録が無ければ `End`。書けない出力先はアクセス違反の返事
/// - 後: そのスレッドの優先度を上げないなら 1、上げるなら 0 を書いて TRUE。使えないハンドルは [`thread_id`] のエラーで FALSE (書かない) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方と書けない出力先。
pub fn get_thread_priority_boost(state: &mut dyn Owners, (handle, out): (Handle, Va)) -> Result<Answer, Halt> {
    let id = match thread(state, handle, THREAD_QUERY_ANY)? {
        Ok(id) => id,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    let disabled = u32::from(state.habits(id).ok_or(lost("優先度の上げ方を読むスレッドの記録が無い"))?.boost_disabled);
    wrote(state, out, disabled)
}

/// `SetThreadExecutionState(要求)`。
///
/// # 契約
/// - 拒む: スレッドの記録が無ければ `End`
/// - 後: 前の要求を返す。[`CONTINUOUS`] を含む要求は覚える。[`Habits::request`] が拒めば ERROR_INVALID_PARAMETER で 0 (何も変えない) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない使い方と書けない出力先。
pub fn set_thread_execution_state(state: &mut dyn Owners, (asked,): (Flags,)) -> Result<Answer, Halt> {
    Ok(match own(state)?.request(asked.0) {
        Some(before) => Answer::new(before),
        None => Answer::fail(WinError::INVALID_PARAMETER, 0),
    })
}

/// `SetThreadStackGuarantee(大きさの場所)`。
///
/// # 契約
/// - 拒む: スレッドの記録が無ければ `End`。触れない場所はアクセス違反の返事
/// - 後: 前の保証を場所へ書き、[`Habits::guarantee`] が受け入れれば TRUE、さもなければ ERROR_INVALID_PARAMETER で FALSE @test(sake::guests procthr::the_default_host_matches_windows)
/// - 失敗: 変えうる state — 書いた後で止まる
///
/// # Errors
/// 扱わない使い方と書けない出力先。
pub fn set_thread_stack_guarantee(state: &mut dyn Owners, (at,): (Va,)) -> Result<Answer, Halt> {
    let asked = u32::from_le_bytes(state.guest().read(at)?);
    let (low, high) = state.stack_span()?;
    let before = own(state)?.guarantee;
    state.guest().write(at, &before.to_le_bytes())?;
    Ok(if own(state)?.guarantee(asked, low..high) { Answer::new(TRUE) } else { Answer::fail(WinError::INVALID_PARAMETER, FALSE) })
}

/// `GetCurrentThreadStackLimits(底の出力先, 終わりの出力先)`。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`。書けない出力先はアクセス違反の返事
/// - 後: 呼んだスレッドのスタックの底 (確保の先頭) と終わりを書く。最後のエラーは変えない @test(sake::guests procthr::the_default_host_matches_windows)
/// - 失敗: 変えうる state — 底を書いた後で止まる
///
/// # Errors
/// 扱わない使い方と書けない出力先。
pub fn get_current_thread_stack_limits(state: &mut dyn Owners, (low_out, high_out): (WordOut, WordOut)) -> Result<Answer, Halt> {
    let (low, high) = state.stack_span()?;
    state.guest().write(low_out.at(), &low_out.encoded(low))?;
    state.guest().write(high_out.at(), &high_out.encoded(high))?;
    Ok(Answer::new(0))
}
