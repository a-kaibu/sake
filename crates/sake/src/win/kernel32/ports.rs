//! 完了ポートの処理の触る所と、ほかの処理からの知らせ。状態は [`sake_kernel32_core::ports`]、知らせを渡す順と
//! 受ける関数は [`sake_kernel32_core::ports::calls`]。
//!
//! 起こすのには、番地ごとの列 ([`super::park`]) と同じスレッドごとの合図を使う。

pub use sake_kernel32_core::ports::{Binding, Handed, Packet, Port, PortKey, Ports, Want, Worker};

use kome::{ObjectId, ProcessId, Resource, SignalMode, SignalOp, SignalSpec, ThreadId};
use sake_kernel32_core::handles::{EndKey, FileKey};
use sake_kernel32_core::pipe::table::types::Open;
use sake_kernel32_core::ports::attach::{AsyncFile, Attaching};
use sake_kernel32_core::ports::calls::{self, Announce, Receiving};
use sake_kernel32_core::wait::calls::Clock;
use sake_winapi::guest::Memory as _;
use sake_winapi::step::Halt;

use crate::end::{Broken, End, or_limit};
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::{Kernel32, needs};
use crate::win::step::stopped;
use crate::win::kernel32::vm::ended;
use crate::win::{Env, state};

/// 起こす合図 `signal` を一度立てる。
fn ring(parking: &super::park::Parking, env: &mut Env<'_>, (process, thread): (ProcessId, ThreadId)) -> Result<(), Halt> {
    let signal = parking.signal(thread).ok_or(Halt::Broken(Broken::State("知らせを待つスレッドの起こす合図が無い")))?;
    env.kernel.signal(process, signal, SignalOp::Set(1))?;
    Ok(())
}

/// スレッド `thread` の起こす合図。無ければ数 0・受け取ると減る合図を作って覚える。
fn parking_signal(parking: &mut super::park::Parking, env: &mut Env<'_>, (process, thread): (ProcessId, ThreadId)) -> Result<ObjectId, Halt> {
    if let Some(signal) = parking.signal(thread) {
        return Ok(signal);
    }
    let signal = env.kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1))?;
    parking.remember(thread, signal);
    Ok(signal)
}

/// 呼び出しの外から知らせを渡すときの触る所。
struct Outside<'a, 'e> {
    kernel32: &'a mut Kernel32,
    process: ProcessId,
    env: &'a mut Env<'e>,
}

impl Announce for Outside<'_, '_> {
    fn ports(&mut self) -> &mut Ports {
        &mut self.kernel32.ports
    }

    fn wake(&mut self, thread: ThreadId) -> Result<(), Halt> {
        ring(&self.kernel32.parking, self.env, (self.process, thread))
    }

    fn level(&mut self, signal: ObjectId, set: bool) -> Result<(), Halt> {
        self.env.kernel.signal(self.process, signal, SignalOp::Set(u64::from(set)))?;
        Ok(())
    }
}

impl Announce for Ctx<'_, '_, Kernel32> {
    fn ports(&mut self) -> &mut Ports {
        &mut self.dll_mut().ports
    }

    fn wake(&mut self, thread: ThreadId) -> Result<(), Halt> {
        let process = self.process();
        let (kernel32, _, env) = self.parts();
        ring(&kernel32.parking, env, (process, thread))
    }

    fn level(&mut self, signal: ObjectId, set: bool) -> Result<(), Halt> {
        let process = self.process();
        self.env().kernel.signal(process, signal, SignalOp::Set(u64::from(set)))?;
        Ok(())
    }
}

impl Receiving for Ctx<'_, '_, Kernel32> {
    fn port_of(&self, handle: Handle) -> Option<PortKey> {
        match self.core().handles.get(handle) {
            Some(Object::Port(port)) => Some(port),
            Some(_) | None => None,
        }
    }

    fn thread(&self) -> ThreadId {
        Ctx::thread(self)
    }

    fn signal(&mut self) -> Result<ObjectId, Halt> {
        let at = (self.process(), Ctx::thread(self));
        let (kernel32, _, env) = self.parts();
        parking_signal(&mut kernel32.parking, env, at)
    }

    fn clock(&mut self) -> Clock<'_> {
        let now = self.env().started();
        Clock { periods: &self.core().periods, now }
    }

    fn write(&mut self, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        let process = self.process();
        self.env().store(process, at, bytes)
    }
}

/// スレッド `thread` が知らせの他のことを待ち始めた。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: ポートに付いて動いていたなら動いている数から外し、空いた所で待つスレッドを起こす @test(sake::guests iocp::the_default_host_matches_windows)
pub(in crate::win) fn blocks(kernel32: &mut Kernel32, process: ProcessId, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
    let Some(worker) = kernel32.ports.workers.get(&thread).copied() else { return Ok(()) };
    let woken = kernel32.ports.stops(thread);
    calls::announce(&mut Outside { kernel32, process, env }, &woken, worker.port).map_err(|halt| ended("完了ポート", halt))
}

/// 終わったスレッド `thread` をポートから外す。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`Ports::forget`]。空いた所で待つスレッドを起こす @test(an_ended_worker_makes_room)
pub(in crate::win) fn thread_exited(kernel32: &mut Kernel32, process: ProcessId, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
    let Some(worker) = kernel32.ports.workers.get(&thread).copied() else { return Ok(()) };
    let woken = kernel32.ports.forget(thread);
    calls::announce(&mut Outside { kernel32, process, env }, &woken, worker.port).map_err(|halt| ended("完了ポート", halt))
}

/// [`post_in`] の、失敗を [`Halt`] で返す形。
pub(in crate::win) fn post_to(kernel32: &mut Kernel32, process: ProcessId, env: &mut Env<'_>, port: PortKey, packet: Packet) -> Result<(), Halt> {
    calls::post(&mut Outside { kernel32, process, env }, port, packet)
}

/// プロセス `process` のポート `port` に知らせ `packet` を積む。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`calls::post`] と同じ @test(sake::guests npport::the_default_host_matches_windows)
/// - 失敗: 変えうる kernel32, env — 積んだ後で起こせずに止まる
pub fn post_in(kernel32: &mut Kernel32, process: ProcessId, env: &mut Env<'_>, port: PortKey, packet: Packet) -> Result<(), End> {
    calls::post(&mut Outside { kernel32, process, env }, port, packet).map_err(|halt| ended("完了ポート", halt))
}

/// 呼んだプロセスのスレッド `thread` の起こす合図。無ければ作る。
///
/// # Errors
///
/// 合図を作れなければ `End`。
///
/// # 契約
/// - 後: 前に作った合図。無ければ作って覚えたもの @test(sake::guests srwlock::the_default_host_matches_windows)
pub fn signal_of(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId) -> Result<ObjectId, End> {
    let process = ctx.process();
    let (kernel32, _, env) = ctx.parts();
    parking_signal(&mut kernel32.parking, env, (process, thread)).map_err(|halt| ended("起こす合図", halt))
}

/// ポート `port` を閉じる。待つスレッドは ERROR_ABANDONED_WAIT_0 で失敗する (起こしてから答える)。
///
/// # Errors
///
/// 閉じるポートが無いか kome の失敗なら `End`。
///
/// # 契約
/// - 後: ポートと結び付きを消し、待つスレッドに閉じたと伝える @test(sake::guests iocp::the_default_host_matches_windows)
pub fn close(ctx: &mut Ctx<'_, '_, Kernel32>, port: PortKey) -> Result<(), End> {
    let process = ctx.process();
    let woken = ctx.dll_mut().ports.remove(port).ok_or(state("閉じる完了ポートが無い"))?;
    calls::announce(ctx, &woken, port).map_err(|halt| ended("CloseHandle", halt))?;
    ctx.env().kernel.release_object(process, port.ready)?;
    Ok(())
}

/// ポート `port` に知らせを積み、受けられる待ちのスレッドを起こす。
///
/// # Errors
///
/// kome の失敗なら `End`。
///
/// # 契約
/// - 後: [`calls::post`] と同じ @test(sake::guests iocp::the_default_host_matches_windows)
pub fn post(ctx: &mut Ctx<'_, '_, Kernel32>, port: PortKey, packet: Packet) -> Result<(), End> {
    calls::post(ctx, port, packet).map_err(|halt| ended("完了ポート", halt))
}

/// 結ぶ関数の触る所は呼び出しの文脈。
#[must_use]
pub fn attaching<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Attaching {
    ctx
}

impl Attaching for Ctx<'_, '_, Kernel32> {
    fn object(&self, handle: Handle) -> Option<Object> {
        self.core().handles.get(handle)
    }

    fn process(&self) -> ProcessId {
        Ctx::process(self)
    }

    fn async_file(&mut self, file: FileKey) -> Option<&mut AsyncFile> {
        needs::async_files_mut(self).get_mut(&file)
    }

    fn pipe_end(&mut self, end: EndKey) -> Option<&mut Open> {
        self.dll_mut().pipes.ends.get_mut(&end)
    }

    fn new_port(&mut self, limit: u32) -> Result<(Handle, PortKey), Halt> {
        let process = Ctx::process(self);
        let made = or_limit(self.env().kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1))).map_err(stopped)?;
        let ready = made.map_err(Halt::Exhausted)?;
        let port = self.dll_mut().ports.insert(limit, ready);
        let handle = self.parts().1.handles.insert(Object::Port(port)).ok_or(Halt::Exhausted(Resource::HostMemory))?;
        Ok((handle, port))
    }
}
