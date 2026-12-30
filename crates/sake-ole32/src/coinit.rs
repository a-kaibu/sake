//! COM の初期化の表の行と、初期化を終える関数 (`CoUninitialize`・`OleUninitialize`、combase の `RoUninitialize`)。初期化する関数の
//! 処理と、測った決まりは [`sake_ole32_core::coinit::calls`]。

use sake::win::ole32::Ole32;
use sake::win::ole32::coinit::entering;
use sake_ole32_core::coinit::calls::{co_initialize, co_initialize_ex, ole_initialize};
use sake_ole32_core::coinit::{Counts, OleRelease, ole_release, release_step};
use sake_num::{Absent, OrAbsent as _};

use sake::win::api::{Api, api, unsupported};
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::leaf::Requests;
use crate::needs;
use sake::end::End;
use sake::win::step::Guest as StepGuest;
use sake_ole32_core::serial::{Serial, co_create_guid};

/// COM の初期化の関数。
pub static APIS: [Api; 6] = [
    api!(Ole32, "CoInitialize", pure(entering::<Ole32>) co_initialize),
    api!(Ole32, "CoInitializeEx", pure(entering::<Ole32>) co_initialize_ex),
    api!(Ole32, "CoUninitialize", portable co_uninitialize),
    api!(Ole32, "OleInitialize", pure(entering::<Ole32>) ole_initialize),
    api!(Ole32, "OleUninitialize", portable ole_uninitialize),
    api!(Ole32, "CoCreateGuid", pure(serial) co_create_guid, loads Guid),
];

/// `CoCreateGuid` が借りる状態。
fn serial<'a>(ctx: &'a mut Ctx<'_, '_, Ole32>) -> Serial<'a> {
    let process = ctx.process();
    let (ole32, _, env) = ctx.neighbours();
    Serial { guest: StepGuest::new(env, process), made: &mut ole32.co_init.guids }
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 回数を一つ減らす。最後の一回なら最後のエラーを ERROR_MOD_NOT_FOUND (サーバを載せていれば 0) にする。初期化していないスレッドは何もしない @test(sake::guests coinit::the_default_host_matches_windows)
pub fn co_uninitialize(ctx: &mut Ctx<'_, '_, Ole32>, requests: Requests<'_, '_>, (): ()) -> Result<Reply, End> {
    uninitialize(ctx, requests)
}

/// COM の初期化の回数を一つ減らす (CoUninitialize・OleUninitialize・RoUninitialize)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 回数を一つ減らして 0 を返す。最後の一回なら載せたサーバを降ろし、種類を忘れて最後のエラーを ERROR_MOD_NOT_FOUND ([`Com::uninitialized_error`]) か 0 にし、エラーの情報を手放す。初期化していないスレッドは何もしない @test(sake::guests coinit::the_default_host_matches_windows) @test(sake::guests oleinit::the_default_host_matches_windows) @test(sake::guests winrtinit::the_default_host_matches_windows) @test(sake::guests comlast::the_default_host_matches_windows) @test(sake::guests errgive::the_default_host_matches_windows) @test(sake::guests comdsound::the_default_host_matches_windows) @test(sake::guests wicloaded::the_default_host_matches_windows) @test(sake::guests wicthread::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, Requests) -> Result<Reply, End>)]
fn uninitialize(ctx: &mut Ctx<'_, '_, Ole32>, mut requests: Requests<'_, '_>) -> Result<Reply, End> {
    let thread = ctx.thread();
    match ctx.dll().co_init.entered.get(&thread).copied().map(release_step) {
        None => Ok(Reply::Return(0)),
        Some(None) => {
            let apartment = ctx.dll_mut().co_init.entered.remove(&thread).map(|entered| entered.apartment);
            let last = ctx.dll().co_init.entered.is_empty();
            let alone = last && ctx.dll().wmi.is_empty();
            ctx.parts().1.deeds.unload_servers(alone);
            if last {
                requests.apartments_ended(ctx)?;
                ctx.dll_mut().security.end();
            }
            let present = needs::automation_present(ctx) || ctx.dll().drops.ended;
            let drops = &mut ctx.dll_mut().drops;
            drops.ended |= drops.marshaled;
            let error = ctx.dll_mut().co_init.uninitialized_error(present);
            ctx.set_last_error(error)?;
            let mut targets = ctx.dll_mut().drops.disconnect(thread);
            targets.extend(super::marshal::apartment_ends(ctx, apartment));
            targets.reverse();
            super::classobj::disconnect(ctx, targets, last)
        }
        Some(Some(entered)) => {
            ctx.dll_mut().co_init.entered.insert(thread, entered);
            Ok(Reply::Return(0))
        }
    }
}

/// # 契約
/// - 拒む: OLE を初期化していないで COM を初期化しているスレッド (測っていない) は `Unsupported`
/// - 後: OLE の回数を一つ減らし、COM の回数を CoUninitialize と同じく減らす (最後の一回は ERROR_MOD_NOT_FOUND)。どちらも初期化していないスレッドは何もしない @test(sake::guests oleinit::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — OLE の回数を減らした後で止まる
fn ole_uninitialize(ctx: &mut Ctx<'_, '_, Ole32>, requests: Requests<'_, '_>, (): ()) -> Result<Reply, End> {
    let thread = ctx.thread();
    let ole = ctx.dll().co_init.ole.get(&thread).copied().absent(Absent::NotFound, 0);
    let co = ctx.dll().co_init.count(thread);
    match ole_release(Counts { ole, com: co }).map_err(|case| unsupported("OleUninitialize", case))? {
        OleRelease::Nothing => Ok(Reply::Return(0)),
        OleRelease::Release => {
            ctx.dll_mut().co_init.ole.insert(thread, ole.saturating_sub(1));
            uninitialize(ctx, requests)
        }
    }
}
