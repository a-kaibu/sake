//! mutex (kernel32 の `CreateMutex*`・`OpenMutex*`・`ReleaseMutex`)。待ちは [`sake_kernel32_core::wait::calls`]。作る・開く・閉じる規則は
//! [`crate::win::kernel32::named`] にある。
//!
//! 名前つきの mutex はイベントと共有する名前空間 ([`crate::win::kernel32::objects`]) から引き、同じ名前の `CreateMutexA` と `OpenMutexA` は同じ mutex の別のハンドルを返す。
//! 最後のハンドルを閉じると mutex と名前が消える。名前は大文字と小文字を区別し、開く権利はハンドルの
//! 使い方を変えない (SYNCHRONIZE だけのハンドルでも放せる、guest/namedmutex.golden)。
//!
//! 持ち主 (スレッド ID) と重ねて持った数をホストが持ち、kome の合図 (取ると消える、上限 1) は
//! 持ち主が無いときだけ 1 にする。持ち主が待ち直すと数を重ねて直ぐに戻り、他のスレッドは合図を待つ。
//! 合図を取ったスレッドが持ち主になる。持ったまま終わったスレッドの mutex は捨てられ (持ち主を外して
//! 合図を 1 にする)、次に持つスレッドへ一度だけ WAIT_ABANDONED を返す (guest/mutex.golden)。


use sake_kernel32_core::wait::mutex::{Gave, Refused};
use kome::{ObjectId, SignalOp};
use sake::win::kernel32::namespace::namespace;
use sake_kernel32_core::sync::creators::{create_mutex_a, create_mutex_w, create_mutex_ex_a, create_mutex_ex_w, open_mutex_a, open_mutex_w};
use sake::win::api::{Api, FALSE, TRUE, api, pseudo};
use sake::win::error::WinError;
use sake::win::kernel32::needs::id_of;
use sake::win::{state, Reply};
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::mutex::MutexKey;
use sake::win::handles::{Handle, Object};

/// mutex の関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "CreateMutexA", narrow pure(namespace) create_mutex_a),
    api!(Kernel32, "CreateMutexW", pure(namespace) create_mutex_w),
    api!(Kernel32, "CreateMutexExA", narrow pure(namespace) create_mutex_ex_a),
    api!(Kernel32, "CreateMutexExW", narrow pure(namespace) create_mutex_ex_w),
    api!(Kernel32, "OpenMutexA", narrow pure(namespace) open_mutex_a),
    api!(Kernel32, "OpenMutexW", narrow pure(namespace) open_mutex_w),
    api!(Kernel32, "ReleaseMutex", portable release_mutex),
];

/// `ReleaseMutex(mutex)`。ハンドルの権利は見ない (SYNCHRONIZE だけのハンドルでも放せる)。
///
/// # 契約
/// - 拒む: 現在のプロセスとスレッドの疑似ハンドルは止める
/// - 後: 持ち主なら数を一つ減らして TRUE。持ち主でなければ ERROR_NOT_OWNER、mutex でないハンドルは ERROR_INVALID_HANDLE で FALSE @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 合図を変えられなければ止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn release_mutex(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    pseudo("ReleaseMutex", handle.0)?;
    let Some(Object::Mutex(mutex)) = ctx.core().handles.get(handle) else {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    };
    match give(ctx, mutex.key)? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(error) => ctx.fail(error, FALSE),
    }
}

/// 呼び出したスレッドが `key` の mutex を一度放す (ReleaseMutex)。
///
/// # 契約
/// - 拒む: 持ち主でなければ ERROR_NOT_OWNER。mutex の状態が無ければ `state` の失敗
/// - 後: 持った数が一つ減り、0 になれば持ち主を外して合図を 1 にする @test(sake::guests mutex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 合図を変えられなければ止まる
pub fn give(ctx: &mut Ctx<'_, '_, Kernel32>, key: MutexKey) -> Result<Result<(), WinError>, End> {
    let process = ctx.process();
    let me = id_of(ctx, ctx.thread())?;
    let mutex = ctx.dll_mut().mutexes.get_mut(key).ok_or(state("mutex のハンドルに状態が無い"))?;
    match mutex.release(me) {
        Ok(Gave::Held) => {}
        Ok(Gave::Freed) => {
            let signal = mutex.signal();
            ctx.env().kernel.signal(process, signal, SignalOp::Add(1))?;
        }
        Err(Refused::NotOwner) => return Ok(Err(WinError::NOT_OWNER)),
        Err(Refused::NoCount) => return Err(state("mutex を持った回数")),
    }
    Ok(Ok(()))
}

/// `key` の mutex の合図 (持ち主が無いときだけ 1)。
///
/// # 契約
/// - 拒む: mutex の状態が無ければ `state` の失敗
/// - 後: 合図の資源 @test(sake::guests waitmany::the_default_host_matches_windows)
pub fn signal_of(kernel32: &Kernel32, key: MutexKey) -> Result<ObjectId, End> {
    Ok(kernel32.mutexes.get(key).ok_or(state("mutex のハンドルに状態が無い"))?.signal())
}

