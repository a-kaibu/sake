//! 待機可能タイマ (kernel32 の `CreateWaitableTimer*`・`OpenWaitableTimer*`・`SetWaitableTimer`・`CancelWaitableTimer`)。作る・開く・閉じる規則は
//! [`crate::win::kernel32::named`] にある。
//!
//! タイマは kome の合図 (手動なら待ちで減らない、自動なら待ちが成立するたびに 1 減る、上限 1) と、それへ
//! 通知する kome のタイマの組である。SetWaitableTimer はタイマを期限以後の最初の時計の割り込みに合わせ、
//! 合図を 0 に戻す。古い体験版 (BGI) は、相対の期限で手動のタイマを設定し、警告可能な
//! WaitForSingleObjectEx で待って一コマの時間を刻む (guest/waittimer.golden)。

#[cfg(kani)]
mod proofs;

use sake::win::portable::SecurityIn;
use sake::win::kernel32::needs;
use sake_kernel32_core::wait::timer::{Head, Reasoned, TimerFlags, cycle_period};
use kome::{ObjectId, SignalMode, SignalSpec};
use sake::end::{End, or_limit};
use sake::guest::Va;
use sake::win::{Reply, abi, state};
use sake::win::abi::Guest;
use sake::win::args::{AccessMask, Ansi, Bool32, Flags, Millis, Param, Period, TextIn, Wide};
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::fault::access_violation;
use sake::win::handles::Handle;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::cycles::Grid;
use crate::named::{Recipe, mode};
use sake::win::kernel32::rights::Kind;
use sake::win::kernel32::waitable::{Setting, Waitable, attached, set, timer_of};

/// 待機可能タイマの関数。
pub static APIS: [Api; 9] = [
    api!(Kernel32, "CreateWaitableTimerA", create_waitable_timer_a),
    api!(Kernel32, "CreateWaitableTimerW", create_waitable_timer_w),
    api!(Kernel32, "CreateWaitableTimerExA", create_waitable_timer_ex_a),
    api!(Kernel32, "CreateWaitableTimerExW", create_waitable_timer_ex_w),
    api!(Kernel32, "OpenWaitableTimerA", open_waitable_timer_a),
    api!(Kernel32, "OpenWaitableTimerW", open_waitable_timer_w),
    api!(Kernel32, "SetWaitableTimer", set_waitable_timer),
    api!(Kernel32, "SetWaitableTimerEx", set_waitable_timer_ex),
    api!(Kernel32, "CancelWaitableTimer", cancel_waitable_timer),
];

/// 理由の文字列の単位の数の上限 (UNICODE_STRING の長さは 16 ビットのバイト数)。
const LONGEST_REASON: usize = 0x7FFF;

/// CancelWaitableTimer の答え: タイマが動いていたか (`armed`) によらず TRUE (Windows 実機: guest/waittimer.golden の
/// cancel_armed・cancel_again)。
///
/// # 契約
/// - 後: いつも TRUE @test(sake::guests waittimer::the_default_host_matches_windows) @kani(waitable_cancel_reply)
///
/// 篩型で絞らない: 真偽はどちらでも (答えは同じ)
const fn cancel_reply(armed: bool) -> u32 {
    match armed {
        true | false => TRUE,
    }
}

/// 止まって合図の無いタイマを作る (呼び出したプロセスの、ハンドルの分とタイマの分の合図の保持を一つずつ持つ)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 待ちで `mode` に減る合図のタイマで、期限を `grid` に合わせる。kome の資源が尽きれば None (作りかけは放す) @test(sake::guests waittimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作りかけを放してから止まる
pub(super) fn make(ctx: &mut Ctx<'_, '_, Kernel32>, mode: SignalMode, grid: Grid) -> Result<Option<ObjectId>, End> {
    let owner = ctx.process();
    let kernel = &mut *ctx.env().kernel;
    let Ok(object) = or_limit(kernel.create_object(owner, SignalSpec::new(mode, 1)))? else { return Ok(None) };
    let Some(timer) = attached(kernel, owner, object)? else {
        kernel.release_object(owner, object)?;
        return Ok(None);
    };
    ctx.dll_mut().waitables.table.insert(object, Waitable { timer, owner, at: None, grid, routine: None });
    Ok(Some(object))
}

/// `CreateWaitableTimerA`。
///
/// # 契約
/// - 拒む: [`named::create_whole`] の拒むもの
/// - 後: 手動か (`manual`) の、止まって合図の無いタイマの [`named::create_whole`] の答え (名前は既定の ANSI コードページ) @test(sake::guests waittimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create_whole`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, Bool32, TextIn<Ansi>)) -> Result<Reply, End>)]
fn create_waitable_timer_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, manual, name): (SecurityIn, Bool32, TextIn<Ansi>)) -> Result<Reply, End> {
    crate::named::create_whole(ctx, "CreateWaitableTimerA", (security, name.into()), Recipe::Timer { mode: mode(manual.0 != 0), grid: Grid::Interrupts })
}

/// `CreateWaitableTimerW`。
///
/// # 契約
/// - 拒む: [`named::create_whole`] の拒むもの
/// - 後: 手動か (`manual`) の、止まって合図の無いタイマの [`named::create_whole`] の答え (名前は UTF-16) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create_whole`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, Bool32, TextIn<Wide>)) -> Result<Reply, End>)]
fn create_waitable_timer_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, manual, name): (SecurityIn, Bool32, TextIn<Wide>)) -> Result<Reply, End> {
    crate::named::create_whole(ctx, "CreateWaitableTimerW", (security, name.into()), Recipe::Timer { mode: mode(manual.0 != 0), grid: Grid::Interrupts })
}

/// CreateWaitableTimerEx の旗 `flags` の、初めの状態。
///
/// # 契約
/// - 拒む: CREATE_WAITABLE_TIMER_MANUAL_RESET (1) と CREATE_WAITABLE_TIMER_HIGH_RESOLUTION (2) の外のビットがあれば None
/// - 後: 1 があれば手動のタイマ、2 があれば期限そのものに合わせるタイマ @test(sake::guests syncex::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はゲストの値で、u32 の全ての値をとる
const fn flagged(flags: u32) -> Option<Recipe> {
    match TimerFlags::of(flags) {
        None => None,
        Some(TimerFlags { manual, fine }) => Some(Recipe::Timer { mode: mode(manual), grid: if fine { Grid::Fine } else { Grid::Interrupts } }),
    }
}

/// `CreateWaitableTimerExA`。
///
/// # 契約
/// - 拒む: [`named::create`] の拒むもの
/// - 後: 旗の誤りは ERROR_INVALID_PARAMETER で NULL、他は [`flagged`] のタイマの [`named::create`] の答え (名前は既定の ANSI コードページ) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, TextIn<Ansi>, Flags, AccessMask)) -> Result<Reply, End>)]
fn create_waitable_timer_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, name, flags, access): (SecurityIn, TextIn<Ansi>, Flags, AccessMask)) -> Result<Reply, End> {
    let Some(recipe) = flagged(flags.0) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
    crate::named::create(ctx, "CreateWaitableTimerExA", (security, name.into()), recipe, access)
}

/// `CreateWaitableTimerExW`。
///
/// # 契約
/// - 拒む: [`named::create`] の拒むもの
/// - 後: 旗の誤りは ERROR_INVALID_PARAMETER で NULL、他は [`flagged`] のタイマの [`named::create`] の答え (名前は UTF-16) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::create`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, TextIn<Wide>, Flags, AccessMask)) -> Result<Reply, End>)]
fn create_waitable_timer_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, name, flags, access): (SecurityIn, TextIn<Wide>, Flags, AccessMask)) -> Result<Reply, End> {
    let Some(recipe) = flagged(flags.0) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
    crate::named::create(ctx, "CreateWaitableTimerExW", (security, name.into()), recipe, access)
}

/// `OpenWaitableTimerA`。
///
/// # 契約
/// - 拒む: [`named::open`] の拒むもの
/// - 後: タイマの [`named::open`] の答え (名前は既定の ANSI コードページ) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::open`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Reply, End>)]
fn open_waitable_timer_a(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Reply, End> {
    crate::named::open(ctx, "OpenWaitableTimerA", Kind::Timer, (access, inherit, name.into()))
}

/// `OpenWaitableTimerW`。
///
/// # 契約
/// - 拒む: [`named::open`] の拒むもの
/// - 後: タイマの [`named::open`] の答え (名前は UTF-16) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`named::open`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, TextIn<Wide>)) -> Result<Reply, End>)]
fn open_waitable_timer_w(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, TextIn<Wide>)) -> Result<Reply, End> {
    crate::named::open(ctx, "OpenWaitableTimerW", Kind::Timer, (access, inherit, name.into()))
}

/// 番地 `reason` の理由 (REASON_CONTEXT) を確かめる。拒むなら、その答え。理由は省電力の記録に出るだけで、タイマの動きは
/// 理由の無い復帰の指定と同じ。呼び出し元で読むので、触れない番地は access violation になる。旗、版、示し方ごとの中身の
/// 順に読む (guest/timerapc.golden の reason の行)。
fn explained(ctx: &mut Ctx<'_, '_, Kernel32>, reason: Va) -> Result<Option<Reply>, End> {
    let flags = match ctx.read_or_raise::<u32>(reason.wrapping_add(4))? {
        Ok(flags) => flags,
        Err(reply) => return Ok(Some(reply)),
    };
    let [version, _, first] = match ctx.read_or_raise::<[u32; 3]>(reason)? {
        Ok(words) => words,
        Err(reply) => return Ok(Some(reply)),
    };
    let refused = match Reasoned::of(Head { version, flags }) {
        None => Some(WinError::INVALID_PARAMETER),
        Some(Reasoned::Unspecified) => None,
        Some(Reasoned::Simple) if first == 0 => Some(WinError::INVALID_PARAMETER),
        Some(Reasoned::Simple) if first & 1 != 0 => Some(WinError::MISALIGNED_REASON),
        Some(Reasoned::Simple) => match blank(ctx, Va::new(first))? {
            Ok(true) => Some(WinError::INVALID_PARAMETER),
            Ok(false) => None,
            Err(reply) => return Ok(Some(reply)),
        },
        Some(Reasoned::Detailed) => {
            let [.., count, strings] = match ctx.read_or_raise::<[u32; 6]>(reason)? {
                Ok(words) => words,
                Err(reply) => return Ok(Some(reply)),
            };
            let mut entry = Va::new(strings);
            for _ in 0..count {
                let string = match ctx.read_or_raise::<u32>(entry)? {
                    Ok(string) => string,
                    Err(reply) => return Ok(Some(reply)),
                };
                if let Err(reply) = blank(ctx, Va::new(string))? {
                    return Ok(Some(reply));
                }
                entry = entry.wrapping_add(4);
            }
            None
        }
    };
    match refused {
        Some(error) => ctx.fail(error, FALSE).map(Some),
        None => Ok(None),
    }
}

/// 番地 `at` の理由の文字列が空か。読めなければ access violation の答え。
fn blank(ctx: &mut Ctx<'_, '_, Kernel32>, at: Va) -> Result<Result<bool, Reply>, End> {
    let eip = ctx.at().eip;
    Ok(match abi::read_wide(ctx.process(), ctx.env(), at, LONGEST_REASON).or_fault()? {
        Ok(text) => Ok(text.is_some_and(|text| text.units().is_empty())),
        Err(fault) => Err(Reply::Raise(access_violation(eip, fault))),
    })
}

/// `SetWaitableTimer(タイマ, 期限, 周期, 完了の手続き, 渡す値, 復帰)`。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, Period, Va, Param, Bool32)) -> Result<Reply, End>)]
fn set_waitable_timer(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, due, period, routine, argument, resume): (Handle, Va, Period, Va, Param, Bool32)) -> Result<Reply, End> {
    set(ctx, "SetWaitableTimer", handle, Setting { due, period, routine, argument, resume })
}

/// `SetWaitableTimerEx(タイマ, 期限, 周期, 完了の手続き, 渡す値, 理由, 遅れてよいミリ秒)`。遅れてよい時間は、期限の時計の割り込みで合図するので使わない。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, Period, Va, Param, Va, Millis)) -> Result<Reply, End>)]
fn set_waitable_timer_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, due, period, routine, argument, reason, _tolerable): (Handle, Va, Period, Va, Param, Va, Millis)) -> Result<Reply, End> {
    // 負の周期は理由を読む前に断る (reason unreadable period)。
    if cycle_period(period.0).is_err() {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let explaining = reason.get() != 0;
    if explaining && let Some(reply) = explained(ctx, reason)? {
        return Ok(reply);
    }
    set(ctx, "SetWaitableTimerEx", handle, Setting { due, period, routine, argument, resume: Bool32(if explaining { TRUE } else { FALSE }) })
}

/// # 契約
/// - 拒む: 疑似ハンドルかレジストリのキーなら `Unsupported`
/// - 後: 待機可能タイマならタイマを (周期の繰り返しも) 止めて (合図はそのまま) TRUE。最後のエラーは変えない @test(sake::guests waittimer::the_default_host_matches_windows)。タイマでないか無いハンドルなら ERROR_INVALID_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn cancel_waitable_timer(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    let object = match timer_of(ctx, "CancelWaitableTimer", handle.0)? {
        Ok(object) => object,
        Err(error) => return ctx.fail(error, FALSE),
    };
    let waitable = ctx.dll_mut().waitables.table.get_mut(&object).ok_or(state("待機可能タイマの状態が無い"))?;
    waitable.at = None;
    waitable.routine = None;
    let timer = waitable.timer;
    needs::cycles_mut(ctx).take(timer);
    let armed = ctx.env().kernel.disarm_timer(timer)?;
    Ok(Reply::Return(cancel_reply(armed)))
}
