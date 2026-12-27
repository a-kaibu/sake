//! 非同期 (FILE_FLAG_OVERLAPPED) の端の要求と、端そのものの合図。
//!
//! 非同期の端の OVERLAPPED の要求は呼んだスレッドを待たせない。済まなければ ERROR_IO_PENDING を返し、済んだ呼び出しの
//! 答え ([`Done`]) は、後で頼んだプロセスのバッファと OVERLAPPED へ書いて、イベントを (無ければ端を) シグナルにする。
//! 端の合図は、同期の端にもある (Windows 実機 guest/npasync.golden)。

use kome::{ProcessId, SignalMode, SignalSpec};

use sake_kernel32_core::pipe::flow::{self, Reach};
use sake_kernel32_core::pipe::link::Done;
pub use sake_kernel32_core::pipe::table::types::{After, Lamp, Later, Which};
use super::{EndKey, Host, ending};
use crate::end::{End, or_limit};
use crate::win::ctx::Ctx;
use crate::win::env::Env;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::overlapped::Status;

/// 端の合図を kome で立てて手放す。
pub trait Signal {
    /// 合図を `value` にする。持つプロセスが終わっていれば何もしない。
    ///
    /// # Errors
    ///
    /// 合図を送れなければ `End`。
    fn set(self, env: &mut Env<'_>, value: u32) -> Result<(), End>;

    /// 合図を手放す。
    ///
    /// # Errors
    ///
    /// 放せなければ `End`。
    fn release(self, env: &mut Env<'_>) -> Result<(), End>;
}

impl Signal for Lamp {
    fn set(self, env: &mut Env<'_>, value: u32) -> Result<(), End> {
        flow::light(env, self, u64::from(value)).map_err(ending)
    }

    fn release(self, env: &mut Env<'_>) -> Result<(), End> {
        if env.alive(self.process) {
            Reach::release(env, self.process, self.object).map_err(ending)?;
        }
        Ok(())
    }
}

/// 済んだ呼び出しの後の合図。
pub trait Apply {
    /// 呼び出しの結果 `done` に合わせて端の合図を変える (失敗なら下げる)。
    ///
    /// # Errors
    ///
    /// 合図を送れなければ `End`。
    fn apply(self, env: &mut Env<'_>, done: &Done) -> Result<(), End>;
}

impl Apply for After {
    fn apply(self, env: &mut Env<'_>, done: &Done) -> Result<(), End> {
        flow::apply(env, self, done).map_err(ending)
    }
}

/// 端の合図を作る。
///
/// # 契約
/// - 拒む: 合図を作れなければ `End`
/// - 後: 非同期の端はシグナルでなく、同期の端はシグナル @test(sake::guests npasync::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — kome の資源の作成に従う
pub fn lamp(ctx: &mut Ctx<'_, '_, Kernel32>, overlapped: bool) -> Result<Lamp, End> {
    let process = ctx.process();
    let spec = SignalSpec::new(SignalMode::Keep, 1).starting_at(u64::from(!overlapped));
    let object = or_limit(ctx.env().kernel.create_object(process, spec))?.map_err(End::Limit)?;
    Ok(Lamp { object, process, overlapped })
}

/// 非同期の要求の結果。
/// [`flow::deliver`]。
///
/// # Errors
///
/// 書けなければ `End`。
pub fn deliver(env: &mut Env<'_>, process: ProcessId, later: &Later, done: Done) -> Result<(u32, Status), End> {
    flow::deliver(env, process, later, done).map_err(ending)
}

/// [`flow::report`]。
///
/// # Errors
///
/// 起こせなければ `End`。
pub fn report(dll: &mut Kernel32, env: &mut Env<'_>, who: (ProcessId, ProcessId), later: &Later, result: (u32, Status)) -> Result<(), End> {
    flow::report(&mut Host { dll, env }, who, later, result).map_err(ending)
}

/// [`flow::cancel`]。
///
/// # Errors
///
/// 知らせられなければ `End`。
pub fn cancel(dll: &mut Kernel32, env: &mut Env<'_>, end: EndKey, who: (ProcessId, ProcessId), which: Which) -> Result<usize, End> {
    flow::cancel(&mut Host { dll, env }, end, who, which).map_err(ending)
}
