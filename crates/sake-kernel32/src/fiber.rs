//! ファイバーの関数の表と、スレッドの終わりと FLS の後始末につなぐ所。中身は [`sake_kernel32_core::thread::fiber`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::callback::FlsDone;
use sake::win::ctx::Ctx;
use sake::win::kernel32::fiber::fibered;
use sake::win::kernel32::{Kernel32, fls, needs};
use sake::win::leaf::Requests;
use sake::win::step::{concluded, ended};
use sake_kernel32_core::thread::fiber::calls::{Deleting, convert_fiber_to_thread, convert_thread_to_fiber, convert_thread_to_fiber_ex, create_fiber, create_fiber_ex, discard, is_thread_a_fiber};

/// ファイバーの関数。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "ConvertThreadToFiber", narrow pure(fibered) convert_thread_to_fiber::<Ctx<'_, '_, Kernel32>>),
    api!(Kernel32, "ConvertThreadToFiberEx", narrow pure(fibered) convert_thread_to_fiber_ex::<Ctx<'_, '_, Kernel32>>),
    api!(Kernel32, "ConvertFiberToThread", narrow pure(fibered) convert_fiber_to_thread::<Ctx<'_, '_, Kernel32>>),
    api!(Kernel32, "CreateFiber", narrow pure(fibered) create_fiber::<Ctx<'_, '_, Kernel32>>),
    api!(Kernel32, "CreateFiberEx", narrow pure(fibered) create_fiber_ex::<Ctx<'_, '_, Kernel32>>),
    api!(Kernel32, "DeleteFiber", delete_fiber),
    api!(Kernel32, "SwitchToFiber", switch_to_fiber),
    api!(Kernel32, "IsThreadAFiber", narrow pure(fibered) is_thread_a_fiber::<Ctx<'_, '_, Kernel32>>),
];

/// `DeleteFiber(lpFiber)`。
///
/// # 契約
/// - 拒む: 知らない番地と、他のスレッドの上で動いているファイバーは `End`
/// - 後: 今のファイバーならスレッドを終了コード 1 で終える。他は FLS の後始末を呼んでから、スタックと記録を放す @test(sake::guests fiber::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Requests, (Va,)) -> Result<Reply, End>)]
fn delete_fiber(ctx: &mut Ctx<'_, '_, Kernel32>, mut requests: Requests<'_, '_>, (record,): (Va,)) -> Result<Reply, End> {
    const API: &str = "DeleteFiber";
    let pending = match sake_kernel32_core::thread::fiber::calls::delete_fiber(fibered(ctx), record).map_err(|halt| ended(API, halt))? {
        Deleting::EndsThread => return needs::end_thread(ctx, &mut requests, 1),
        Deleting::Cleans(pending) => pending,
    };
    if let Some(reply) = fls::cleanups(fls::listed(pending), FlsDone::Fiber(record)) {
        return Ok(reply);
    }
    let outcome = discard(fibered(ctx), record);
    concluded(ctx, API, outcome)
}

/// 切り替えの頼み ([`sake::win::Windows`] の `switch_fiber` が扱う)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
const fn switch_to_fiber(_: &mut Ctx<'_, '_, Kernel32>, (record,): (Va,)) -> Result<Reply, End> {
    Ok(Reply::Fiber(record))
}
