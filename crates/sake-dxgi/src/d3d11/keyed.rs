//! 錠付きの共有の資源: IDXGIKeyedMutex と、錠を持たない資源への命令の扱い。
//!
//! 実機 (guest/d3d11keyed.golden・d3d11keyeddraw.golden・d3d11keyedbind.golden): 錠の持ち主は資源の物一つ (開き直した物は別)。
//! 持たない資源は深さのほかの口に結べず、写す・消す・更新する・段を作る・解く命令は何もしない。返すと口から外れる。持ち主が
//! 消えても錠は空かない。

use kome::{Interruptible, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode, WaitStart};
use sake::end::{End, or_limit};
use sake::win::api::{Dll, unsupported};
use sake::win::args::{ComObject, HighHalf, LowHalf, Millis};
use sake::win::ctx::Ctx;
use sake::win::kernel32::wait::deadline_after;
use sake::win::ole32::com::S_OK;
use sake::win::{Pending, Reply, state};
use sake_d3d11_core::lives::Id;
use sake_d3d11_core::resource::MISC_KEYED;
use sake_d3d11_core::sharing::{Acquired, Key, Mutex};

use super::Kind as Child;
use super::bind::unbind;
use super::cases::D3d11Case;
use super::command::Command;
use super::multithread::drop_wake;
use crate::dxgi::object::Kind;
use crate::dxgi::{Acquiring, Dxgi, INVALID_CALL};
use sake_d3d11_core::pipeline::{Pipeline, Slot};

/// WAIT_TIMEOUT。
const TIMED_OUT: u32 = 0x102;

impl Dxgi {
    /// 番号 `id` が錠付きの資源か。
    pub(crate) fn keyed(&self, id: Id) -> bool {
        let Ok(root) = self.root(id) else { return false };
        matches!(self.object(root).map(|object| &object.kind), Ok(Kind::Child(Child::Resource(resource))) if resource.misc & MISC_KEYED != 0)
    }

    /// 番号 `id` が、錠を持っていない錠付きの資源か。
    pub(crate) fn locked_out(&self, id: Id) -> bool {
        self.keyed(id) && !self.root(id).is_ok_and(|root| self.mutexes.get(&root).is_some_and(|mutex| mutex.holds(id)))
    }

    /// 番号 `id` が、錠を持たない資源の見え方か。
    pub(super) fn view_locked_out(&self, id: Id) -> bool {
        self.view_of(id).is_some_and(|view| self.locked_out(view.resource))
    }

    /// 待ったまま終わったスレッドを、錠を待つ者から除く。
    pub(super) fn forget_acquiring(&mut self, thread: ThreadId) {
        if let Some(acquiring) = self.acquiring.remove(&thread)
            && let Ok(root) = self.root(acquiring.resource)
            && let Some(mutex) = self.mutexes.get_mut(&root)
        {
            mutex.forget(thread);
        }
    }
}

/// 面 `this` の IDXGIKeyedMutex の、資源の物と中身を持つ資源の番号。
fn keyed_resource(dxgi: &Dxgi, api: &'static str, this: u32) -> Result<(Id, Id), End> {
    let (id, _) = dxgi.resource(api, this)?;
    Ok((id, dxgi.root(id)?))
}

/// IDXGIKeyedMutex::AcquireSync。
///
/// # 契約
/// - 拒む: 錠付きの資源でないか、合図を作れなければ `End`
/// - 後: 空いていて鍵が合えば S_OK。自分が持つなら DXGI_ERROR_INVALID_CALL。他は時間まで待ち、取れなければ WAIT_TIMEOUT @test(sake::guests d3d11keyed::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 合図を作れなければ止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, LowHalf, HighHalf, Millis)) -> Result<Reply, End>)]
pub(crate) fn acquire_sync(ctx: &mut Ctx<'_, '_, Dxgi>, (this, low, high, millis): (ComObject, LowHalf, HighHalf, Millis)) -> Result<Reply, End> {
    const API: &str = "IDXGIKeyedMutex::AcquireSync";
    let (id, root) = keyed_resource(ctx.dll(), API, this.0)?;
    let key = Key { low: low.0, high: high.0 }.value();
    let mutexes = &mut ctx.dll_mut().mutexes;
    if mutexes.get_mut(&root).is_none() {
        mutexes.insert(root, Mutex::default());
    }
    let mutex = mutexes.get_mut(&root).ok_or(state("作った錠が無い"))?;
    match mutex.acquire(id, key) {
        Acquired::Taken => return Ok(Reply::Return(S_OK)),
        Acquired::Again => return Ok(Reply::Return(INVALID_CALL)),
        Acquired::Busy if millis.0 == 0 => return Ok(Reply::Return(TIMED_OUT)),
        Acquired::Busy => {}
    }
    let thread = ctx.thread();
    let deadline = deadline_after(&ctx.core().periods, ctx.now(), millis.0);
    let process = ctx.process();
    let wake = ctx.env().kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1))?;
    ctx.dll_mut().acquiring.insert(thread, Acquiring { resource: id, wake });
    ctx.dll_mut().mutexes.get_mut(&root).ok_or(state("待つ錠が無い"))?.wait(thread, id, key);
    match or_limit(ctx.env().kernel.wait(thread, &[wake], WaitMode::Any, deadline, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Leaf(Dll::Dxgi))),
        Ok(WaitStart::Done(_)) => Err(state("渡されていない錠の合図が立っている")),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// 待ちが解けて起きたとき。時間切れまで錠を渡されなければ、待つ者に残っている。
///
/// # 契約
/// - 拒む: 待っていないスレッドか、合図を消せなければ `End`
/// - 後: 渡されていれば S_OK、時間切れは WAIT_TIMEOUT @test(sake::guests d3d11keyed::the_default_host_matches_windows)
pub(super) fn woken(ctx: &mut Ctx<'_, '_, Dxgi>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let acquiring = ctx.dll_mut().acquiring.remove(&thread).ok_or(state("錠を待っていないスレッドが起きた"))?;
    drop_wake(ctx, acquiring.wake)?;
    let waiting = match ctx.dll().root(acquiring.resource) {
        Ok(root) => ctx.dll_mut().mutexes.get_mut(&root).is_some_and(|mutex| mutex.forget(thread)),
        Err(_gone) => false,
    };
    Ok(Reply::Return(if waiting { TIMED_OUT } else { S_OK }))
}

/// IDXGIKeyedMutex::ReleaseSync。
///
/// # 契約
/// - 拒む: 錠付きの資源でないか、口を空にできなければ `End`
/// - 後: 持たなければ DXGI_ERROR_INVALID_CALL。他は鍵を残して返し、資源を全ての口から外し、同じ鍵を待つ初めの者に渡して起こす @test(sake::guests d3d11keyed::the_default_host_matches_windows) @test(sake::guests d3d11keyedbind::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 合図を立てられなければ止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, LowHalf, HighHalf)) -> Result<Reply, End>)]
pub(crate) fn release_sync(ctx: &mut Ctx<'_, '_, Dxgi>, (this, low, high): (ComObject, LowHalf, HighHalf)) -> Result<Reply, End> {
    const API: &str = "IDXGIKeyedMutex::ReleaseSync";
    let (id, root) = keyed_resource(ctx.dll(), API, this.0)?;
    let key = Key { low: low.0, high: high.0 }.value();
    let Some(Ok(next)) = ctx.dll_mut().mutexes.get_mut(&root).map(|mutex| mutex.release(id, key)) else {
        return Ok(Reply::Return(INVALID_CALL));
    };
    unbind(ctx, id)?;
    if let Some(next) = next {
        let wake = ctx.dll().acquiring.get(&next).ok_or(state("錠を渡すスレッドの合図が無い"))?.wake;
        let process = ctx.process();
        ctx.env().kernel.signal(process, wake, SignalOp::Set(1))?;
    }
    Ok(Reply::Return(S_OK))
}

/// パイプラインの深さのほかの口に、錠を持たない資源が付いていれば拒む。
fn admit_pipeline(dxgi: &Dxgi, api: &'static str, pipeline: &Pipeline<Id>) -> Result<(), End> {
    for (slot, id) in pipeline.bound() {
        if slot != Slot::Depth && (dxgi.locked_out(id) || dxgi.view_locked_out(id)) {
            return Err(unsupported(api, D3d11Case::KeyedUnheld));
        }
    }
    Ok(())
}

/// 命令を行うか。持たない資源を読み書きする写し・消し・更新・解き・段作りは行わない。
///
/// # 契約
/// - 拒む: 錠を持たない資源を口 (深さのほか) や引数のバッファや数の行き先に持つ描画と Dispatch と数の写しは `End`
/// - 後: 写し・消し・更新・解き・段作りは、持たない資源があれば偽 @test(sake::guests d3d11keyedbind::the_default_host_matches_windows) @test(sake::guests d3d11keyeddraw::the_default_host_matches_windows)
pub(super) fn admit(dxgi: &Dxgi, api: &'static str, command: &Command) -> Result<bool, End> {
    let moves = matches!(command, Command::Fill { .. } | Command::Write { .. } | Command::Copy { .. } | Command::Resolve { .. } | Command::Mips { .. });
    if moves {
        return Ok(!command.objects().into_iter().any(|id| dxgi.locked_out(id)));
    }
    // 違う命令の欄を一つの束縛にする or パターンは Flux が落ちるので、命令ごとに見る。
    if let Command::Draw { pipeline, .. } = command {
        admit_pipeline(dxgi, api, pipeline)?;
    }
    if let Command::Dispatch { pipeline, .. } = command {
        admit_pipeline(dxgi, api, pipeline)?;
    }
    if let Command::Indirect { pipeline, arguments, .. } = command {
        admit_pipeline(dxgi, api, pipeline)?;
        admit_buffer(dxgi, api, *arguments)?;
    }
    if let Command::DispatchIndirect { pipeline, arguments, .. } = command {
        admit_pipeline(dxgi, api, pipeline)?;
        admit_buffer(dxgi, api, *arguments)?;
    }
    if let Command::CopyCount { into, .. } = command {
        admit_buffer(dxgi, api, *into)?;
    }
    Ok(true)
}

/// 引数のバッファや数の行き先 `id` の錠を持たなければ拒む。
fn admit_buffer(dxgi: &Dxgi, api: &'static str, id: Id) -> Result<(), End> {
    if dxgi.locked_out(id) { Err(unsupported(api, D3d11Case::KeyedUnheld)) } else { Ok(()) }
}
