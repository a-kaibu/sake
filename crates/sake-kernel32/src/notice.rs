//! 記憶域の要求にならない OVERLAPPED (パイプと NUL の読み書き、LockFileEx・UnlockFileEx) の、結果の置き場と済んだ知らせのイベント。
//!
//! 呼ぶと Internal が STATUS_PENDING になり、要求が装置に届いて済めば (失敗でも)、Internal に NTSTATUS、InternalHigh に
//! 転送量が入り、イベントがシグナルになる。その前に断られた要求は STATUS_PENDING を残す
//! (Windows 実機 guest/overlap.golden と guest/overlapedge.golden)。ファイルの読み書きは [`super::overlapped`] が扱う。
//! 規則は [`sake_kernel32_core::notice`] にあり、ここは呼び出しの文脈とつなぐだけ。

use kome::{ObjectId, SignalOp};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::step::Memory;
use sake::win::ctx::Ctx;
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::notice::Notice;
use sake::win::kernel32::overlapped::Status;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::step::{self, Answer, Halt};
use sake::win::word::Word;
use sake_kernel32_core::notice::{self, Area, Sheet};
use sake::win::error::WinError;

/// 呼び出しの文脈を、[`Sheet`] にする。
pub(super) struct Papers<'c, 'a, 'e>(pub(super) &'c mut Ctx<'a, 'e, Kernel32>);

impl Sheet for Papers<'_, '_, '_> {
    fn width(&self) -> Word {
        needs::word(self.0)
    }

    fn object(&self, handle: u32) -> Option<Object> {
        self.0.core().handles.get(Handle(handle))
    }

    fn read(&mut self, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        let process = self.0.process();
        Memory::load(self.0.env(), process, at, into)
    }

    fn write(&mut self, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        let process = self.0.process();
        Memory::store(self.0.env(), process, at, bytes)
    }

    fn signal(&mut self, object: ObjectId, value: u64) -> Result<(), Halt> {
        let process = self.0.process();
        self.0.env().kernel.signal(process, object, SignalOp::Set(value))?;
        Ok(())
    }

    fn retain(&mut self, object: ObjectId) -> Result<(), Halt> {
        let process = self.0.process();
        self.0.env().kernel.retain_object(process, object)?;
        Ok(())
    }

    fn release(&mut self, object: ObjectId) -> Result<(), Halt> {
        let process = self.0.process();
        self.0.env().kernel.release_object(process, object)?;
        Ok(())
    }
}

/// [`Sheet`] の操作の失敗を、返事かこの実行の終わりにする。
fn replied<T>(ctx: &Ctx<'_, '_, Kernel32>, outcome: Result<T, Halt>) -> Result<Result<T, Reply>, End> {
    match outcome {
        Ok(value) => Ok(Ok(value)),
        Err(halt) => step::halted("GetOverlappedResult", ctx.at(), halt).map(Err),
    }
}

/// [`Sheet`] の操作の、値を返さない失敗。
fn ran(ctx: &Ctx<'_, '_, Kernel32>, outcome: Result<(), Halt>) -> Result<(), End> {
    replied(ctx, outcome)?.map_err(|_| sake::win::state("メモリに触れない操作が例外になった"))
}

/// [`notice::area`]。
pub(super) fn area(ctx: &mut Ctx<'_, '_, Kernel32>, at: u32) -> Result<Result<Area, Reply>, End> {
    let outcome = notice::area(&mut Papers(ctx), at);
    replied(ctx, outcome)
}

/// [`notice::begun`]。
pub(super) fn begun(ctx: &mut Ctx<'_, '_, Kernel32>, at: u32) -> Result<Result<Area, Reply>, End> {
    let outcome = notice::begun(&mut Papers(ctx), at);
    replied(ctx, outcome)
}

/// [`notice::placed`]。
pub(super) fn placed(ctx: &mut Ctx<'_, '_, Kernel32>, area: Option<Area>, reading: bool) -> Result<Result<Option<Notice>, WinError>, End> {
    let outcome = notice::placed(&mut Papers(ctx), area, reading);
    replied(ctx, outcome)?.map_err(|_| sake::win::state("要求を始める操作が例外になった"))
}

/// [`notice::kept`]。
pub(super) fn kept(ctx: &mut Ctx<'_, '_, Kernel32>, notice: Notice) -> Result<(), End> {
    let outcome = notice::kept(&mut Papers(ctx), notice);
    ran(ctx, outcome)
}

/// [`notice::left`]。
pub(super) fn left(ctx: &mut Ctx<'_, '_, Kernel32>, notice: Notice) -> Result<(), End> {
    let outcome = notice::left(&mut Papers(ctx), notice);
    ran(ctx, outcome)
}

/// [`notice::finished`]。
///
/// # Errors
///
/// 合図を送れなければ `End`。
pub fn finished(ctx: &mut Ctx<'_, '_, Kernel32>, notice: Option<Notice>, status: Status, count: u32) -> Result<Reply, End> {
    let outcome: Result<Answer, Halt> = notice::finished(&mut Papers(ctx), notice, status, count);
    step::concluded(ctx, "GetOverlappedResult", outcome)
}
