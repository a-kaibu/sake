//! 非同期 (FILE_FLAG_OVERLAPPED) の端の要求と、端そのものの合図。
//!
//! 非同期の端の OVERLAPPED の要求は呼んだスレッドを待たせない。済まなければ ERROR_IO_PENDING を返し、済んだ呼び出しの
//! 答え ([`Done`]) は、後で頼んだプロセスのバッファと OVERLAPPED へ書いて、イベントを (無ければ端を) シグナルにする。
//! 端の合図は、同期の端にもある (Windows 実機 guest/npasync.golden)。

use kome::{ProcessId, ProcessPhase, SignalMode, SignalOp, SignalSpec, };

use sake_kernel32_core::pipe::link::{Done};
pub use sake_kernel32_core::pipe::table::types::{After, Lamp, Later, Which};
use super::{EndKey, advance, short};
use crate::end::{End, or_limit};
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::env::Env;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::overlapped::{self, Status, words};
use crate::win::kernel32::ports::{self, Binding, Packet};
use crate::win::state;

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

    /// 合図を `value` にする。持つプロセスが終わっていれば、待てる者がいないので何もしない。
    ///
    /// # 契約
    /// - 拒む: 合図を送れなければ `End`
    /// - 後: 持つプロセスが生きていれば、合図は `value` @test(sake::guests npasync::the_default_host_matches_windows)
    fn set(self, env: &mut Env<'_>, value: u32) -> Result<(), End> {
        if env.kernel.process_phase(self.process) == Ok(ProcessPhase::Alive) {
            env.kernel.signal(self.process, self.object, SignalOp::Set(u64::from(value)))?;
        }
        Ok(())
    }

    /// 合図を手放す。
    ///
    /// # 契約
    /// - 拒む: 放せなければ `End`
    /// - 後: 持つプロセスが生きていれば、保持を一つ減らす @test(sake::guests npasync::the_default_host_matches_windows)
    fn release(self, env: &mut Env<'_>) -> Result<(), End> {
        if env.kernel.process_phase(self.process) == Ok(ProcessPhase::Alive) {
            env.kernel.release_object(self.process, self.object)?;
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
    /// 呼び出しが `done` で済んだときの合図。
    ///
    /// # 契約
    /// - 拒む: 合図を送れなければ `End`
    /// - 後: 断られた呼び出しはシグナルでなく、他は覚えた値 @test(sake::guests npasync::the_default_host_matches_windows)
    fn apply(self, env: &mut Env<'_>, done: &Done) -> Result<(), End> {
        let value = if matches!(done, Done::Refused(_) | Done::Failed(_)) { Some(0) } else { self.value };
        match value {
            Some(value) => self.lamp.set(env, value),
            None => Ok(()),
        }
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
struct Outcome {
    bytes: Vec<u8>,
    status: Status,
    count: u32,
}

/// 答え `done` の、OVERLAPPED に書く形。
///
/// # 契約
/// - 拒む: 読み書きでもつなぎでもない答えは内部の不変条件の違反
/// - 後: 読んだバイトと状態と転送量。読み残しは STATUS_BUFFER_OVERFLOW、断りはその状態で 0 @test(sake::guests npasync::the_default_host_matches_windows)
fn outcome(done: Done) -> Result<Outcome, End> {
    Ok(match done {
        Done::Fine => Outcome { bytes: Vec::new(), status: Status::Success, count: 0 },
        Done::Read(bytes, more) => {
            let count = short(bytes.len())?;
            Outcome { bytes, status: if more { Status::MoreData } else { Status::Success }, count }
        }
        Done::Wrote(len) => Outcome { bytes: Vec::new(), status: Status::Success, count: short(len)? },
        Done::Refused(status) | Done::Failed(status) => Outcome { bytes: Vec::new(), status, count: 0 },
        Done::Peeked { .. } | Done::Looked(_) => return Err(state("非同期の要求の答えの種類")),
    })
}

/// 要求の結果を、頼んだプロセス `process` のバッファと OVERLAPPED へ書き、イベントか端をシグナルにする。
///
/// # 契約
/// - 拒む: バッファか OVERLAPPED に書けなくなっていれば `Unsupported`
/// - 後: 状態と転送量。イベントの無い要求は、端の合図を消していなければシグナルにする @test(sake::guests npasync::the_default_host_matches_windows) @test(sake::guests npport::the_default_host_matches_windows)
/// - 失敗: 変えうる env — 途中まで書いて止まる
pub fn deliver(env: &mut Env<'_>, process: ProcessId, later: &Later, done: Done) -> Result<(u32, Status), End> {
    let Outcome { bytes, status, count } = outcome(done)?;
    let lost = || unsupported("GetOverlappedResult", Kernel32Case::OverlappedLost);
    if !bytes.is_empty() {
        abi::write_bytes(process, env, later.buffer, &bytes).or_fault()?.map_err(|_| lost())?;
    }
    abi::write_bytes(process, env, later.notice.base, &words(later.width, overlapped::Outcome { status: status.code(), count })).or_fault()?.map_err(|_| lost())?;
    match later.notice.event {
        Some(event) => {
            env.kernel.signal(process, event, SignalOp::Set(1))?;
        }
        None if later.quiet.handle => {}
        None => later.lamp.set(env, 1)?,
    }
    Ok((count, status))
}

/// 結んだポートへ、済んだ要求を知らせる。
///
/// # 契約
/// - 拒む: [`ports::post_in`] の拒むもの
/// - 後: ポートがあれば知らせを積む。呼んでいるプロセス `current` でないプロセス `process` のポートの知らせは、呼び出しの終わりに届ける @test(sake::guests npport::the_default_host_matches_windows) @test(sake::guests npchild::the_default_host_matches_windows)
/// - 失敗: 変えうる dll, env — [`ports::post_in`] に従う
pub fn report(dll: &mut Kernel32, env: &mut Env<'_>, (current, process): (ProcessId, ProcessId), later: &Later, (count, status): (u32, Status)) -> Result<(), End> {
    let Some(Binding { port, key }) = later.port else { return Ok(()) };
    let packet = Packet { key, overlapped: later.notice.base.get(), status, count };
    if current != process {
        dll.pipes.outbox.push((process, port, packet));
        return Ok(());
    }
    ports::post_in(dll, process, env, port, packet)
}

/// 待たせていた要求が済んだ。
///
/// # 契約
/// - 拒む: [`deliver`]・[`report`] の拒むもの
/// - 後: 結果を書いて結んだポートへ知らせ、保持していたイベントを放す。終わったプロセスの要求は何も書かない @test(sake::guests npasync::the_default_host_matches_windows) @test(sake::guests npport::the_default_host_matches_windows)
/// - 失敗: 変えうる dll, env — [`deliver`]・[`report`] に従う
pub(super) fn finished(dll: &mut Kernel32, env: &mut Env<'_>, (current, process): (ProcessId, ProcessId), later: &Later, done: Done) -> Result<(), End> {
    if env.kernel.process_phase(process) != Ok(ProcessPhase::Alive) {
        return Ok(());
    }
    let result = deliver(env, process, later, done)?;
    report(dll, env, (current, process), later, result)?;
    match later.notice.event {
        Some(event) => Ok(env.kernel.release_object(process, event)?),
        None => Ok(()),
    }
}

/// 端 `end` の要求のうち `which` のものを取り消し、取り消した数を返す。
///
/// # 契約
/// - 拒む: [`finished`] の拒むもの
/// - 後: 取り消した要求は STATUS_CANCELLED で済み、後ろに並んでいたものを進める @test(sake::guests npasync::the_default_host_matches_windows)
/// - 失敗: 変えうる dll, env — 途中の要求まで済ませて止まる
pub fn cancel(dll: &mut Kernel32, env: &mut Env<'_>, end: EndKey, (current, process): (ProcessId, ProcessId), which: Which) -> Result<usize, End> {
    let gone = dll.pipes.withdraw(end, process, which);
    for (owner, later) in &gone {
        finished(dll, env, (current, *owner), later, Done::Refused(Status::Cancelled))?;
    }
    if let Some((_, later)) = gone.first() {
        advance(dll, env, later.link, (current, None))?;
    }
    Ok(gone.len())
}
