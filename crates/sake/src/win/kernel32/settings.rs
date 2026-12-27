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

use crate::win::portable::WordOut;
use sake_save::Save;
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, CURRENT_PROCESS, FALSE, TRUE, api, unsupported};
use crate::win::args::{Bool32, Flags};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::class::Class;
use crate::win::kernel32::needs;
use crate::win::kernel32::priority;
use crate::win::kernel32::sync::caller;
use crate::win::{PAGE, state};

/// 設定の関数。
pub static APIS: [Api; 11] = [
    api!(Kernel32, "SetErrorMode", portable set_error_mode),
    api!(Kernel32, "GetErrorMode", get_error_mode),
    api!(Kernel32, "SetThreadErrorMode", set_thread_error_mode),
    api!(Kernel32, "GetThreadErrorMode", get_thread_error_mode),
    api!(Kernel32, "SetProcessPriorityBoost", set_process_priority_boost),
    api!(Kernel32, "GetProcessPriorityBoost", get_process_priority_boost),
    api!(Kernel32, "SetThreadPriorityBoost", set_thread_priority_boost),
    api!(Kernel32, "GetThreadPriorityBoost", get_thread_priority_boost),
    api!(Kernel32, "SetThreadExecutionState", set_thread_execution_state),
    api!(Kernel32, "SetThreadStackGuarantee", portable set_thread_stack_guarantee),
    api!(Kernel32, "GetCurrentThreadStackLimits", portable get_current_thread_stack_limits),
];

/// SEM_NOALIGNMENTFAULTEXCEPT (一度立てると降りない)。
const NO_ALIGNMENT_FAULT: u32 = 4;
/// スレッドのエラーモードのビット (SEM_FAILCRITICALERRORS・SEM_NOGPFAULTERRORBOX・SEM_NOOPENFILEERRORBOX)。
const THREAD_MODES: u32 = 0x8003;
/// ES_CONTINUOUS。
const CONTINUOUS: u32 = 0x8000_0000;
/// 電源の要求のビット (ES_CONTINUOUS・ES_SYSTEM_REQUIRED・ES_DISPLAY_REQUIRED・ES_AWAYMODE_REQUIRED)。
const EXECUTION_STATES: u32 = CONTINUOUS | AWAY_MODE | 3;
/// ES_AWAYMODE_REQUIRED ([`CONTINUOUS`] と共にだけ求められる)。
const AWAY_MODE: u32 = 0x40;
/// スタックの保証に使えない大きさ (見張りのページと、その前の 1 ページ)。
const GUARANTEE_MARGIN: u32 = 2 * PAGE;
/// PROCESS_SET_INFORMATION。
pub(super) const SET_INFORMATION: u32 = 0x200;
/// PROCESS_QUERY_INFORMATION か PROCESS_QUERY_LIMITED_INFORMATION。
pub const QUERY_ANY: u32 = 0x1400;

/// プロセスの設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::win) struct Settings {
    /// エラーモード (SetErrorMode)。
    #[save(1)]
    error_mode: u32,
    /// 待ちの明けたスレッドの優先度を上げない (SetProcessPriorityBoost)。
    #[save(2)]
    boost_disabled: bool,
    /// 優先度の種類 (SetPriorityClass)。
    #[save(3)]
    pub(super) class: Class,
    /// 背景の処理の最中か (SetPriorityClass の PROCESS_MODE_BACKGROUND_BEGIN から END まで)。
    #[save(4)]
    pub(super) background: bool,
}

/// スレッドの設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::win) struct Habits {
    /// 待ちの明けたときに優先度を上げない (SetThreadPriorityBoost)。
    #[save(1)]
    boost_disabled: bool,
    /// エラーモード (SetThreadErrorMode、[`THREAD_MODES`] の中の値)。
    #[save(2)]
    error_mode: u32,
    /// 電源の要求 (SetThreadExecutionState、いつも [`CONTINUOUS`] を含む)。
    #[save(3)]
    execution: u32,
    /// スタックの溢れの例外の処理に残す大きさ (SetThreadStackGuarantee、ページの倍数)。
    #[save(4)]
    guarantee: u32,
}

impl Settings {
    /// 始めの設定 (親から受け継ぐエラーモードは 0)。
    pub(in crate::win) const START: Settings = Settings { error_mode: 0, boost_disabled: false, class: Class::Normal, background: false };

    /// 作るスレッドの始めの設定。
    ///
    /// # 契約
    /// - 後: [`Habits::START`] の、優先度の上げ方だけをプロセスのものにした設定 @kani(thread_settings)
    ///
    /// 篩型で絞らない: 整数を受け取らず、設定を写すだけ
    pub(in crate::win) const fn habits(self) -> Habits {
        Habits { boost_disabled: self.boost_disabled, ..Habits::START }
    }
}

impl Habits {
    /// 作ったばかりのスレッドの設定。
    pub(in crate::win) const START: Habits = Habits { boost_disabled: false, error_mode: 0, execution: CONTINUOUS, guarantee: 0 };

    /// 優先度を上げないかどうかを `disabled` にする。
    #[flux_rs::spec(fn(&mut Self, bool))]
    pub(in crate::win) const fn set_boost_disabled(&mut self, disabled: bool) {
        self.boost_disabled = disabled;
    }

    /// 電源の要求 `asked` を受けて、前の要求を返す。
    ///
    /// # 契約
    /// - 拒む: [`EXECUTION_STATES`] の外のビットを含むか、[`CONTINUOUS`] の無い [`AWAY_MODE`] なら `None` (何も変えない)
    /// - 後: 前の要求を返す。`asked` が [`CONTINUOUS`] を含めばそれを覚え、含まなければ変えない @kani(execution_states)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<u32>)]
    const fn request(&mut self, asked: u32) -> Option<u32> {
        if asked & !EXECUTION_STATES != 0 || asked & (AWAY_MODE | CONTINUOUS) == AWAY_MODE {
            return None;
        }
        let before = self.execution;
        if asked & CONTINUOUS != 0 {
            self.execution = asked;
        }
        Some(before)
    }

    /// 大きさ `room` のスタックで、保証を少なくとも `asked` バイトにする。
    ///
    /// # 契約
    /// - 拒む: ページに切り上げた大きさが、`room` から [`GUARANTEE_MARGIN`] を引いた大きさ以上なら偽 (何も変えない)
    /// - 後: 保証は、前の保証とページに切り上げた `asked` の大きい方。真 @kani(stack_guarantees)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> bool)]
    const fn guarantee(&mut self, asked: u32, room: u32) -> bool {
        let Some(rounded) = asked.checked_next_multiple_of(PAGE) else { return false };
        if rounded >= room.saturating_sub(GUARANTEE_MARGIN) {
            return false;
        }
        if rounded > self.guarantee {
            self.guarantee = rounded;
        }
        true
    }
}

/// エラーモード `before` のプロセスに `asked` を置いた後のエラーモード。
///
/// # 契約
/// - 後: `asked` に、`before` の [`NO_ALIGNMENT_FAULT`] を残したもの @kani(process_error_modes)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
const fn combined(before: u32, asked: u32) -> u32 {
    asked | (before & NO_ALIGNMENT_FAULT)
}

/// 呼んだスレッドの設定に `act` を行った答え。
///
/// # 契約
/// - 拒む: スレッドの状態か記録が無ければ `End`
/// - 後: 呼んだスレッドの設定を渡した `act` の答え @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記録を引く途中で止まる
fn own<R>(ctx: &mut Ctx<'_, '_, Kernel32>, act: impl FnOnce(&mut Habits) -> R) -> Result<R, End> {
    let id = caller(ctx, ctx.thread())?;
    let Some(habits) = ctx.parts().1.records.habits(id) else { return Err(state("呼んだスレッドの記録が無い")) };
    Ok(act(habits))
}

/// ハンドルの持つ権利。求める権利と取り違えないよう別の型にする。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Held(pub u32);

/// 権利 `access` のハンドルで、`right` のどれかの権利の要ることができるか。
///
/// # 契約
/// - 拒む: `access` が `right` のどれも持たなければ ERROR_ACCESS_DENIED @kani(handle_rights)
/// - 後: 一つでも持てば `Ok` @kani(handle_rights) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 権利はどの値でも (ビットを見るだけ)
pub const fn granted(access: Held, right: u32) -> Result<(), WinError> {
    if access.0 & right != 0 { Ok(()) } else { Err(WinError::ACCESS_DENIED) }
}

/// 自分のプロセスを指すハンドル `handle` の権利。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは `Unsupported`
/// - 後: 疑似ハンドルなら全ての権利、自分のプロセスのハンドルならそれを開いた権利、プロセスでなければ ERROR_INVALID_HANDLE @test(sake::guests procthr::the_default_host_matches_windows) @test(sake::guests othermem::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub fn own_access(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle) -> Result<Result<Held, WinError>, End> {
    if handle.0 == CURRENT_PROCESS {
        return Ok(Ok(Held(u32::MAX)));
    }
    match ctx.core().handles.get(handle) {
        Some(Object::Process(access)) => Ok(Ok(Held(access))),
        Some(Object::ChildProcess(_)) => Err(unsupported(api, Kernel32Case::ChildProcessSettings)),
        Some(Object::Desktop | Object::Station) => Err(unsupported(api, Kernel32Case::RegistryKeyHandle)),
        Some(Object::Event(_) | Object::Port(_) | Object::File(_) | Object::Null | Object::Pipe(_) | Object::ConsoleOutput(_) | Object::Thread(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Key(..) | Object::Change(_)) | None => {
            Ok(Err(WinError::INVALID_HANDLE))
        }
    }
}

/// ハンドル `handle` が `right` のどれかの権利で指す、自分のプロセス。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは `Unsupported`
/// - 後: 疑似ハンドルか、`right` のどれかを持つ自分のプロセスのハンドルなら `Ok`、権利が無ければ ERROR_ACCESS_DENIED、プロセスでなければ ERROR_INVALID_HANDLE @test(sake::guests procthr::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub fn own_process(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, right: u32) -> Result<Result<(), WinError>, End> {
    Ok(own_access(ctx, api, handle)?.and_then(|access| granted(access, right)))
}

/// `SetErrorMode(旗)`。
///
/// # 契約
/// - 拒む: なし
/// - 後: エラーモードを [`combined`] の値にし、前の値を返す。最後のエラーは変えない (guest/procthr.golden の mode) @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Flags,)) -> Result<Reply, End>)]
fn set_error_mode(ctx: &mut Ctx<'_, '_, Kernel32>, (mode,): (Flags,)) -> Result<Reply, End> {
    let before = ctx.dll().settings.error_mode;
    ctx.dll_mut().settings.error_mode = combined(before, mode.0);
    Ok(Reply::Return(before))
}

/// `GetErrorMode()`。
///
/// # 契約
/// - 拒む: なし
/// - 後: プロセスのエラーモード。最後のエラーは変えない @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn get_error_mode(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().settings.error_mode))
}

/// `SetThreadErrorMode(旗, 前の旗の出力先)`。
///
/// # 契約
/// - 拒む: スレッドの記録が無ければ `End`。書けない出力先はアクセス違反の返事
/// - 後: [`THREAD_MODES`] の外のビットを含めば ERROR_INVALID_PARAMETER で FALSE (何も変えず書かない)。さもなければ呼んだスレッドの旗にし、出力先が NULL でなければ前の旗を書いて TRUE @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 旗を変えた後で書けない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Flags, Va)) -> Result<Reply, End>)]
fn set_thread_error_mode(ctx: &mut Ctx<'_, '_, Kernel32>, (mode, old): (Flags, Va)) -> Result<Reply, End> {
    if mode.0 & !THREAD_MODES != 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let before = own(ctx, |habits| core::mem::replace(&mut habits.error_mode, mode.0))?;
    if old.get() != 0
        && let Err(reply) = ctx.write_or_raise(old, &before.to_le_bytes())?
    {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// `GetThreadErrorMode()`。
///
/// # 契約
/// - 拒む: スレッドの記録が無ければ `End`
/// - 後: 呼んだスレッドのエラーモード。最後のエラーは変えない @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記録を引く途中で止まる
fn get_thread_error_mode(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(own(ctx, |habits| habits.error_mode)?))
}

/// `SetProcessPriorityBoost(プロセス, 上げないか)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは `Unsupported`
/// - 後: 自分のプロセスと、今ある全てのスレッドの上げ方を `disabled` が 0 でないかにして TRUE。プロセスを変えられないハンドルは [`own_process`] のエラーで FALSE @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Bool32)) -> Result<Reply, End>)]
fn set_process_priority_boost(ctx: &mut Ctx<'_, '_, Kernel32>, (process, disabled): (Handle, Bool32)) -> Result<Reply, End> {
    if let Err(error) = own_process(ctx, "SetProcessPriorityBoost", process, SET_INFORMATION)? {
        return ctx.fail(error, FALSE);
    }
    let (kernel32, core, _) = ctx.parts();
    kernel32.settings.boost_disabled = disabled.0 != 0;
    core.records.set_boosts_disabled(disabled.0 != 0);
    Ok(Reply::Return(TRUE))
}

/// `GetProcessPriorityBoost(プロセス, 答えの出力先)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは `Unsupported`。書けない出力先はアクセス違反の返事
/// - 後: 自分のプロセスの優先度を上げないなら 1、上げるなら 0 を書いて TRUE。プロセスを問えないハンドルは [`own_process`] のエラーで FALSE (書かない) @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn get_process_priority_boost(ctx: &mut Ctx<'_, '_, Kernel32>, (process, out): (Handle, Va)) -> Result<Reply, End> {
    if let Err(error) = own_process(ctx, "GetProcessPriorityBoost", process, QUERY_ANY)? {
        return ctx.fail(error, FALSE);
    }
    let disabled = u32::from(ctx.dll().settings.boost_disabled);
    Ok(Reply::after(ctx.write_or_raise(out, &disabled.to_le_bytes())?, Reply::Return(TRUE)))
}

/// `SetThreadPriorityBoost(スレッド, 上げないか)`。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルは `Unsupported`。スレッドの記録が無ければ `End`
/// - 後: そのスレッドの上げ方を `disabled` が 0 でないかにして TRUE。使えないハンドルは [`priority::thread_id`] のエラーで FALSE @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Bool32)) -> Result<Reply, End>)]
fn set_thread_priority_boost(ctx: &mut Ctx<'_, '_, Kernel32>, (thread, disabled): (Handle, Bool32)) -> Result<Reply, End> {
    let id = match priority::thread_id(ctx, "SetThreadPriorityBoost", thread, priority::SET_ANY)? {
        Ok(id) => id,
        Err(error) => return ctx.fail(error, FALSE),
    };
    ctx.parts().1.records.habits(id).ok_or(state("優先度の上げ方を置くスレッドの記録が無い"))?.boost_disabled = disabled.0 != 0;
    Ok(Reply::Return(TRUE))
}

/// `GetThreadPriorityBoost(スレッド, 答えの出力先)`。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルは `Unsupported`。スレッドの記録が無ければ `End`。書けない出力先はアクセス違反の返事
/// - 後: そのスレッドの優先度を上げないなら 1、上げるなら 0 を書いて TRUE。使えないハンドルは [`priority::thread_id`] のエラーで FALSE (書かない) @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn get_thread_priority_boost(ctx: &mut Ctx<'_, '_, Kernel32>, (thread, out): (Handle, Va)) -> Result<Reply, End> {
    let id = match priority::thread_id(ctx, "GetThreadPriorityBoost", thread, priority::QUERY_ANY)? {
        Ok(id) => id,
        Err(error) => return ctx.fail(error, FALSE),
    };
    let disabled = u32::from(ctx.parts().1.records.habits(id).ok_or(state("優先度の上げ方を読むスレッドの記録が無い"))?.boost_disabled);
    Ok(Reply::after(ctx.write_or_raise(out, &disabled.to_le_bytes())?, Reply::Return(TRUE)))
}

/// `SetThreadExecutionState(要求)`。
///
/// # 契約
/// - 拒む: スレッドの記録が無ければ `End`
/// - 後: 前の要求を返す。[`CONTINUOUS`] を含む要求は覚える。[`Habits::request`] が拒めば ERROR_INVALID_PARAMETER で 0 (何も変えない) @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Flags,)) -> Result<Reply, End>)]
fn set_thread_execution_state(ctx: &mut Ctx<'_, '_, Kernel32>, (asked,): (Flags,)) -> Result<Reply, End> {
    match own(ctx, |habits| habits.request(asked.0))? {
        Some(before) => Ok(Reply::Return(before)),
        None => ctx.fail(WinError::INVALID_PARAMETER, 0),
    }
}

/// `SetThreadStackGuarantee(大きさの場所)`。
///
/// # 契約
/// - 拒む: スレッドの記録が無ければ `End`。触れない場所はアクセス違反の返事
/// - 後: 前の保証を場所へ書き、[`Habits::guarantee`] が受け入れれば TRUE、さもなければ ERROR_INVALID_PARAMETER で FALSE @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn set_thread_stack_guarantee(ctx: &mut Ctx<'_, '_, Kernel32>, (at,): (Va,)) -> Result<Reply, End> {
    let asked = match ctx.read_or_raise::<[u8; 4]>(at)? {
        Ok(bytes) => u32::from_le_bytes(bytes),
        Err(reply) => return Ok(reply),
    };
    let (low, high) = needs::stack_span(ctx)?;
    let before = own(ctx, |habits| habits.guarantee)?;
    if let Err(reply) = ctx.write_or_raise(at, &before.to_le_bytes())? {
        return Ok(reply);
    }
    if own(ctx, |habits| habits.guarantee(asked, high.wrapping_sub(low)))? { Ok(Reply::Return(TRUE)) } else { ctx.fail(WinError::INVALID_PARAMETER, FALSE) }
}

/// `GetCurrentThreadStackLimits(底の出力先, 終わりの出力先)`。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`。書けない出力先はアクセス違反の返事
/// - 後: 呼んだスレッドのスタックの底 (確保の先頭) と終わりを書く。最後のエラーは変えない @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 底を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (WordOut, WordOut)) -> Result<Reply, End>)]
fn get_current_thread_stack_limits(ctx: &mut Ctx<'_, '_, Kernel32>, (low_out, high_out): (WordOut, WordOut)) -> Result<Reply, End> {
    let (low, high) = needs::stack_span(ctx)?;
    if let Err(reply) = ctx.write_or_raise(low_out.at(), &low_out.encoded(low))? {
        return Ok(reply);
    }
    Ok(Reply::after(ctx.write_or_raise(high_out.at(), &high_out.encoded(high))?, Reply::Return(0)))
}

#[cfg(kani)]
mod proofs;
