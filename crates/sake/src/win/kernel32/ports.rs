//! 完了ポートで待つスレッドを起こすことと、ハンドルの合図。状態は [`sake_kernel32_core::ports`]。
//!
//! 起こすのには、番地ごとの列 ([`super::park`]) と同じスレッドごとの合図を使う。

pub use sake_kernel32_core::ports::{Binding, Handed, Packet, Port, PortKey, Ports, Want, Worker};

use kome::{ProcessId, SignalOp, ThreadId};

use crate::end::End;
use crate::win::kernel32::Kernel32;
use crate::win::{Env, state};

/// 起こすスレッド `threads` の合図を立てる。
///
/// # 契約
/// - 拒む: 合図の無いスレッドか、kome の失敗なら `End`
/// - 後: 全ての合図の数が 1 @test(sake::guests iocp::the_default_host_matches_windows)
/// - 失敗: 変えうる env — 途中まで立てて止まる
#[flux_rs::spec(fn(&Kernel32, ProcessId, &mut Env, &[ThreadId]) -> Result<(), End>)]
pub fn wake(kernel32: &Kernel32, process: ProcessId, env: &mut Env<'_>, threads: &[ThreadId]) -> Result<(), End> {
    for thread in threads {
        let signal = kernel32.parking.signal(*thread).ok_or(state("知らせを待つスレッドの起こす合図が無い"))?;
        env.kernel.signal(process, signal, SignalOp::Set(1))?;
    }
    Ok(())
}

/// ポート `key` のハンドルの合図を、知らせが残っているかに合わせる。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 知らせが残れば立ち、無ければ下りる。閉じたポートなら何もしない @test(sake::guests iocp::the_default_host_matches_windows)
pub fn show(kernel32: &Kernel32, process: ProcessId, env: &mut Env<'_>, key: PortKey) -> Result<(), End> {
    if let Some(port) = kernel32.ports.ports.get(&key) {
        env.kernel.signal(process, key.ready, SignalOp::Set(u64::from(!port.packets.is_empty())))?;
    }
    Ok(())
}

/// スレッド `thread` が知らせの他のことを待ち始めた。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: ポートに付いて動いていたなら動いている数から外し、空いた所で待つスレッドを起こす @test(sake::guests iocp::the_default_host_matches_windows)
pub(in crate::win) fn blocks(kernel32: &mut Kernel32, process: ProcessId, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
    let Some(worker) = kernel32.ports.workers.get(&thread).copied() else { return Ok(()) };
    let woken = kernel32.ports.stops(thread);
    announce(kernel32, process, env, worker.port, &woken)
}

/// 終わったスレッド `thread` をポートから外す。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`Ports::forget`]。空いた所で待つスレッドを起こす @test(an_ended_worker_makes_room)
pub(in crate::win) fn thread_exited(kernel32: &mut Kernel32, process: ProcessId, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
    let Some(worker) = kernel32.ports.workers.get(&thread).copied() else { return Ok(()) };
    let woken = kernel32.ports.forget(thread);
    announce(kernel32, process, env, worker.port, &woken)
}

/// ポート `port` の空いた所に来たスレッド `woken` を起こす。
#[flux_rs::spec(fn(&Kernel32, ProcessId, &mut Env, PortKey, &[ThreadId]) -> Result<(), End>)]
fn announce(kernel32: &Kernel32, process: ProcessId, env: &mut Env<'_>, port: PortKey, woken: &[ThreadId]) -> Result<(), End> {
    wake(kernel32, process, env, woken)?;
    show(kernel32, process, env, port)
}

/// プロセス `process` のポート `port` に知らせ `packet` を積む。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`post`] と同じ @test(sake::guests npport::the_default_host_matches_windows)
/// - 失敗: 変えうる kernel32, env — 積んだ後で起こせずに止まる
pub fn post_in(kernel32: &mut Kernel32, process: ProcessId, env: &mut Env<'_>, port: PortKey, packet: Packet) -> Result<(), End> {
    let Some(entry) = kernel32.ports.ports.get_mut(&port) else { return Ok(()) };
    entry.packets.push_back(packet);
    let woken = kernel32.ports.release(port);
    announce(kernel32, process, env, port, &woken)
}
