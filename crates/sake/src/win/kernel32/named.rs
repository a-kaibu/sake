//! 待ち合わせのオブジェクト (イベント・セマフォ・mutex・待機可能タイマ) を、名前と権利で作る・開く・閉じる。
//!
//! 種類ごとの関数 (A 版・W 版・Ex 版) は引数を [`Recipe`] と権利にするだけで、名前空間・権利・ハンドルの数の規則はここに一度だけ書く
//! (guest/syncex.golden)。確かめる順は、作るときは、セマフォの数、監査の権利、
//! 名前の誤り、種類の違い、他の権利で、開くときは、名前の誤り、無い名前、種類の違い、監査の権利、他の権利である。

use kome::ObjectId;

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::objects::{Closed, Shared};
use crate::win::kernel32::mutex;

/// `shared` を待つ合図。
///
/// # 契約
/// - 拒む: 写像か、状態の無い mutex は `state` の失敗
/// - 後: イベント・セマフォ・タイマはその合図、mutex は持ち主が無いときだけ立つ合図 @test(sake::guests syncex::the_default_host_matches_windows)
pub fn signal(kernel32: &Kernel32, shared: Shared) -> Result<ObjectId, End> {
    match shared {
        Shared::Event(object) | Shared::Semaphore(object) | Shared::Timer(object) => Ok(object),
        Shared::Mutex(key) => mutex::signal_of(kernel32, key),
        Shared::Section(_) => Err(crate::win::state("写像を待ち合わせのオブジェクトとして扱った")),
    }
}

/// `shared` のハンドルを一つ閉じる。最後のハンドルなら、名前と状態 (mutex・タイマ) も消える。
///
/// # 契約
/// - 前: `shared` のハンドルは表から外した @caller
/// - 拒む: 登録が無ければ `state` の失敗、待っているスレッドのある mutex の最後のハンドルを閉じることは止める
/// - 後: ハンドルの分の合図の保持を放し、ハンドルの数が一つ減る @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests waittimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数を減らした後で止まる
pub(super) fn close(ctx: &mut Ctx<'_, '_, Kernel32>, shared: Shared) -> Result<(), End> {
    let (process, signal) = (ctx.process(), signal(ctx.dll(), shared)?);
    if ctx.dll_mut().objects.closed(shared)? == Closed::Last {
        match shared {
            Shared::Mutex(key) => mutex::forget(ctx.dll_mut(), key)?,
            Shared::Timer(object) => {
                let (kernel32, core, env) = ctx.parts();
                kernel32.waitables.forget(&mut core.cycles, env.kernel, object, None)?;
            }
            Shared::Event(_) | Shared::Semaphore(_) | Shared::Section(_) => {}
        }
    }
    // 合図はハンドルごとに保持したので、閉じたハンドルの分を放す。
    ctx.env().kernel.release_object(process, signal)?;
    Ok(())
}

