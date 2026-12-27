//! 済んだ呼び出しを知らせる: 端の合図、非同期の要求のバッファと OVERLAPPED、イベントと完了ポート。

use kome::ProcessId;
use sake_core::end::Broken;
use sake_winapi::step::Halt;

use crate::cases::Kernel32Case;
use crate::files::overlapped::{Outcome, words};
use crate::ports::Packet;
use crate::status::Status;

use super::super::link::Done;
use super::super::table::short;
use super::super::table::types::{After, Lamp, Later};
use super::{Reach, World};

/// 端の合図を `value` にする。持つプロセスが終わっていれば、待てる者がいないので何もしない。
///
/// # Errors
///
/// 合図を送れなければ [`Halt`]。
///
/// # 契約
/// - 後: 持つプロセスが生きていれば、合図は `value` @test(a_finished_request_is_told_where_it_asked)
pub fn light<W: Reach + ?Sized>(world: &mut W, lamp: Lamp, value: u64) -> Result<(), Halt> {
    if world.alive(lamp.process) {
        world.signal(lamp.process, lamp.object, value)?;
    }
    Ok(())
}

/// 呼び出しの結果 `done` に合わせて端の合図を変える (失敗なら下げる)。
///
/// # Errors
///
/// 合図を送れなければ [`Halt`]。
///
/// # 契約
/// - 後: 失敗なら 0、成功なら [`After`] の値 (無ければ変えない) @test(no_request_is_lost_or_told_twice)
pub fn apply<W: Reach + ?Sized>(world: &mut W, after: After, done: &Done) -> Result<(), Halt> {
    let value = if matches!(done, Done::Refused(_) | Done::Failed(_)) { Some(0) } else { after.value };
    match value {
        Some(value) => light(world, after.lamp, u64::from(value)),
        None => Ok(()),
    }
}

/// 非同期の要求の答え `done` の、受け取るバイトと状態と転送量。
fn outcome(done: Done) -> Result<(Vec<u8>, Status, u32), Broken> {
    Ok(match done {
        Done::Fine => (Vec::new(), Status::Success, 0),
        Done::Read(bytes, more) => {
            let count = short(bytes.len())?;
            (bytes, if more { Status::MoreData } else { Status::Success }, count)
        }
        Done::Wrote(len) => (Vec::new(), Status::Success, short(len)?),
        Done::Refused(status) | Done::Failed(status) => (Vec::new(), status, 0),
        Done::Peeked { .. } | Done::Looked(_) => return Err(Broken::State("非同期の要求の答えの種類")),
    })
}

/// 非同期の要求 `later` の結果を、頼んだプロセス `process` のバッファと OVERLAPPED に書いて合図する。返すのは転送量と状態。
///
/// # Errors
///
/// 書けなければ、置き場が失われた要求として拒む。
///
/// # 契約
/// - 後: バッファ、OVERLAPPED の順に書き、イベントがあればイベント、無く消されていなければ端の合図を立てる @test(a_finished_request_is_told_where_it_asked)
pub fn deliver<W: Reach + ?Sized>(world: &mut W, process: ProcessId, later: &Later, done: Done) -> Result<(u32, Status), Halt> {
    let (bytes, status, count) = outcome(done).map_err(Halt::Broken)?;
    let lost = |_| Halt::Refused(Kernel32Case::OverlappedLost.into());
    if !bytes.is_empty() {
        world.write(process, later.buffer, &bytes).map_err(lost)?;
    }
    world.write(process, later.notice.base, &words(later.width, Outcome { status: status.code(), count })).map_err(lost)?;
    match later.notice.event {
        Some(event) => world.signal(process, event, 1)?,
        None if later.quiet.handle => {}
        None => light(world, later.lamp, 1)?,
    }
    Ok((count, status))
}

/// 要求の結果を、結んだ完了ポートに知らせる。他のプロセスの分は、そのプロセスが次に動くときに届ける。
///
/// # Errors
///
/// 起こせなければ [`Halt`]。
///
/// # 契約
/// - 後: ポートが無ければ何もしない。呼んでいるプロセスのポートには直ぐに、他は届ける箱に積む @test(a_finished_request_is_told_where_it_asked)
pub fn report<N: PartialEq + Clone, W: World<N> + ?Sized>(world: &mut W, (current, process): (ProcessId, ProcessId), later: &Later, (count, status): (u32, Status)) -> Result<(), Halt> {
    let Some(binding) = later.port else { return Ok(()) };
    let packet = Packet { key: binding.key, overlapped: later.notice.base.get(), status, count };
    if current != process {
        world.pipes().outbox.push((process, binding.port, packet));
        return Ok(());
    }
    world.post(process, binding.port, packet)
}

/// 済んだ非同期の要求を知らせ、持っていたイベントを放す。終わったプロセスの要求は捨てる。
pub(super) fn finished<N: PartialEq + Clone, W: World<N> + ?Sized>(world: &mut W, (current, process): (ProcessId, ProcessId), later: &Later, done: Done) -> Result<(), Halt> {
    if !world.alive(process) {
        return Ok(());
    }
    let result = deliver(world, process, later, done)?;
    report(world, (current, process), later, result)?;
    match later.notice.event {
        Some(event) => world.release(process, event),
        None => Ok(()),
    }
}
