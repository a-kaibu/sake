//! 待機 (kernel32 の WaitForSingleObject)。

use crate::win::cases::Kernel32Case;
use kome::{Deadline, Instant, Interruptible, WaitMode, WaitStart};

use crate::win::winmm::timer::Periods;

use crate::win::error::{INFINITE, WAIT_FAILED, WinError};
use crate::win::handles::{Handle, Object};
use crate::win::api::{Api, api, pseudo, unsupported};
use crate::win::{Pending, Reply, state};
use crate::end::{End, or_limit};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 関数の表。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "WaitForSingleObject", wait_for_single_object),
];

/// 今から `millis` ミリ秒の待ちの期限 (INFINITE なら無し)。0 は今 (待たずに確かめるだけ)、他は時計の割り込みで
/// 解ける ([`Periods::wake_after`]、Windows 実機: guest/sleepgrid.golden)。
///
/// # 契約
/// - 後: INFINITE なら `Deadline::Never`、0 なら今、他は今から `millis` ミリ秒の後の最初の時計の割り込み @test(sake::guests sleepgrid::the_default_host_matches_windows)
///
/// 篩型で絞らない: ミリ秒はどの値でも (期限を計算するだけ)
#[flux_rs::spec(fn(&Periods, Instant, u32) -> Deadline)]
pub(super) fn deadline_after(periods: &Periods, now: Instant, millis: u32) -> Deadline {
    match millis {
        INFINITE => Deadline::Never,
        0 => Deadline::At(now),
        _ => Deadline::At(periods.wake_after(now, millis)),
    }
}

/// # 契約
/// - 拒む: 疑似ハンドル、ファイルとコンソールのハンドルの待機なら `End`。スレッドのハンドルに記録が無ければ内部の不変条件の違反
/// - 後: イベントとスレッドは待ち (済めば WAIT_OBJECT_0 か WAIT_TIMEOUT、まだなら待たせる)、ミューテックスはその待ちへ渡す。無いハンドルなら ERROR_INVALID_HANDLE で WAIT_FAILED
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちを始める途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn wait_for_single_object(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, millis): (u32, u32)) -> Result<Reply, End> {
    let thread = ctx.thread();
    const API: &str = "WaitForSingleObject";
    pseudo(API, handle)?;
    let deadline = deadline_after(&ctx.core().periods, ctx.now(), millis);
    let object = match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Event(object) | Object::Semaphore(object)) => object,
        Some(Object::Thread(id)) => ctx.core().records.exit(id).ok_or(state("スレッドのハンドルに記録が無い"))?,
        Some(Object::Mutex(key)) => return crate::win::kernel32::mutex::wait(ctx, key, deadline),
        Some(Object::File(_) | Object::ConsoleInput | Object::ConsoleOutput(_)) => {
            return Err(unsupported(API, Kernel32Case::WaitFileOrConsole));
        }
        Some(Object::Key(_)) => return Err(unsupported(API, Kernel32Case::RegistryKeyHandle)),
        Some(Object::Process(_)) => return Err(unsupported(API, Kernel32Case::WaitProcess)),
        None => return ctx.fail(WinError::INVALID_HANDLE, WAIT_FAILED),
    };
    match or_limit(ctx.env().kernel.wait(thread, &[object], WaitMode::Any, deadline, Interruptible::No))? {
        Ok(WaitStart::Done(outcome)) => Ok(Reply::Return(crate::win::wait_value(outcome)?)),
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Wait)),
        Err(_) => ctx.fail(WinError::NO_SYSTEM_RESOURCES, WAIT_FAILED),
    }
}
