//! ID3D10Multithread (装置と直ちの文脈が同じ装置の守りの旗と錠を見せる。guest/d3d10mt.golden)。
//!
//! Enter・Leave は守りの旗によらず装置の再帰する錠を取り、放す。待つスレッドは kome の合図で止め、放すスレッドが錠を渡して起こす。

use kome::{Deadline, ObjectId, Interruptible, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode, WaitStart};
use sake::end::{End, or_limit};
use sake::win::{Pending, Reply};
use sake::win::api::{Dll, unsupported};
use sake::win::args::{ComObject, Number};
use sake::win::ctx::{Ctx, DllState};
use sake::win::leaf::{Hooks, Waits, enter};
use sake::win::state;
use sake_d3d11_core::gate::{Entered, Refused};
use sake_d3d11_core::lives::Id;
use crate::d3d11::cases::D3d11Case;
use crate::d3d11::keyed;
use crate::dxgi::{Dxgi, Entering};

/// 本体の出来事を受ける関数。
pub(crate) const HOOKS: Hooks = Hooks {
    waits: Some(Waits {
        woken: |loans, process, at, _| {
            let mut ctx: Ctx<'_, '_, Dxgi> = enter(loans, process, at)?;
            let thread = ctx.thread();
            if ctx.dll().acquiring.contains_key(&thread) { keyed::woken(&mut ctx) } else { woken(&mut ctx) }
        },
        forget: |loans, win, thread| {
            let dxgi = Dxgi::lend(loans, win.process()).ok_or(state("dxgi の状態"))?.0;
            dxgi.forget_acquiring(thread);
            dxgi.forget_entering(thread)
        },
    }),
    ..Hooks::NONE
};

impl Dxgi {
    /// 面 `this` (装置か直ちの文脈の ID3D10Multithread) の装置の番号。
    fn locked_device(&self, api: &'static str, this: u32) -> Result<Id, End> {
        self.device_of(self.id(api, this)?)
    }

    /// 待ったまま終わったスレッドを、待つ者から除く。
    fn forget_entering(&mut self, thread: ThreadId) -> Result<(), End> {
        if let Some(entering) = self.entering.remove(&thread) {
            self.device_at_mut(entering.device)?.gate.forget(thread);
        }
        Ok(())
    }
}

/// ID3D10Multithread::Enter。
///
/// # 契約
/// - 拒む: 面でないか、重ねた回数が尽きれば `End`
/// - 後: 装置の錠を取る。他のスレッドが持っていれば、渡されるまで止まる @test(sake::guests d3d10mt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn enter_lock(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID3D10Multithread::Enter";
    let device = ctx.dll().locked_device(API, this.0)?;
    let thread = ctx.thread();
    match ctx.dll_mut().device_at_mut(device)?.gate.enter(thread) {
        Ok(Entered::Taken) => return Ok(Reply::Return(0)),
        Ok(Entered::Queued) => {}
        Err(Refused::TooDeep) => return Err(unsupported(API, D3d11Case::TooDeep)),
        Err(Refused::NotHeld) => return Err(state("入る錠が持ち主でないと断った")),
    }
    let process = ctx.process();
    let wake = match or_limit(ctx.env().kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1)))? {
        Ok(object) => object,
        Err(resource) => return Err(End::Limit(resource)),
    };
    ctx.dll_mut().entering.insert(thread, Entering { device, wake });
    match or_limit(ctx.env().kernel.wait(thread, &[wake], WaitMode::Any, Deadline::Never, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Leaf(Dll::Dxgi))),
        Ok(WaitStart::Done(_)) => Err(state("立っていない合図の待ちが直ちに解けた")),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// 錠を渡されたスレッドが起きる。
///
/// # 契約
/// - 拒む: 待っていないスレッドなら `state` の失敗
/// - 後: 合図を手放して返る @test(sake::guests d3d10mt::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 手放せなければ止まる
fn woken(ctx: &mut Ctx<'_, '_, Dxgi>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let entering = ctx.dll_mut().entering.remove(&thread).ok_or(state("錠を待っていないスレッドが起きた"))?;
    drop_wake(ctx, entering.wake)?;
    Ok(Reply::Return(0))
}

/// 起きたスレッドの合図 `wake` を消す。
pub(super) fn drop_wake(ctx: &mut Ctx<'_, '_, Dxgi>, wake: ObjectId) -> Result<(), End> {
    let process = ctx.process();
    Ok(ctx.env().kernel.release_object(process, wake)?)
}

/// ID3D10Multithread::Leave。
///
/// # 契約
/// - 拒む: 面でないか、錠を持っていなければ `End`
/// - 後: 一度放す。空いて待つスレッドがあれば、先頭に渡して起こす @test(sake::guests d3d10mt::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 合図を立てられなければ止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn leave_lock(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID3D10Multithread::Leave";
    let device = ctx.dll().locked_device(API, this.0)?;
    let thread = ctx.thread();
    let next = match ctx.dll_mut().device_at_mut(device)?.gate.leave(thread) {
        Ok(next) => next,
        Err(Refused::NotHeld) => return Err(unsupported(API, D3d11Case::NotHeld)),
        Err(Refused::TooDeep) => return Err(state("出る錠が重ね過ぎと断った")),
    };
    if let Some(next) = next {
        let wake = ctx.dll().entering.get(&next).ok_or(state("錠を渡すスレッドの合図が無い"))?.wake;
        let process = ctx.process();
        ctx.env().kernel.signal(process, wake, SignalOp::Set(1))?;
    }
    Ok(Reply::Return(0))
}

/// ID3D10Multithread::SetMultithreadProtected。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 0 でなければ守り、前の旗を返す @test(sake::guests d3d10mt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Number)) -> Result<Reply, End>)]
pub(super) fn set_protected(ctx: &mut Ctx<'_, '_, Dxgi>, (this, on): (ComObject, Number)) -> Result<Reply, End> {
    let device = ctx.dll().locked_device("ID3D10Multithread::SetMultithreadProtected", this.0)?;
    let before = ctx.dll_mut().device_at_mut(device)?.protect(on.0 != 0);
    Ok(Reply::Return(u32::from(before)))
}

/// ID3D10Multithread::GetMultithreadProtected。
///
/// # 契約
/// - 拒む: 面でなければ `End`
/// - 後: 守りの旗 @test(sake::guests d3d10mt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_protected(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID3D10Multithread::GetMultithreadProtected";
    let device = ctx.dll().locked_device(API, this.0)?;
    Ok(Reply::Return(u32::from(ctx.dll_mut().device_at_mut(device)?.protected())))
}
