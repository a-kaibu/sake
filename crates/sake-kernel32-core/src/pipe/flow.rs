//! パイプの呼び出しを進め、済んだものを知らせる: 待つスレッドを起こし、非同期の要求は頼んだプロセスのバッファと
//! OVERLAPPED へ書いてイベント・端の合図・完了ポートに知らせる。kome の合図とゲストのメモリと完了ポートは [`World`] の口。

#[cfg(test)]
mod tests;

use kome::{ObjectId, ProcessId, ThreadId};
use sake_core::end::Broken;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::cases::Kernel32Case;
use crate::files::overlapped::words;
use crate::ports::{Packet, PortKey};
use crate::status::Status;
use crate::sync::EndKey;

use super::link::{Done, Side, Stage};
use super::table::types::{After, Lamp, Later, LinkKey, Which};
use super::table::{Pipes, short};

/// 知らせる先のプロセス: 合図とメモリ。
pub trait Reach {
    /// プロセス `process` が生きているか。
    fn alive(&self, process: ProcessId) -> bool;

    /// `process` の合図 `object` を `value` にする。
    ///
    /// # Errors
    ///
    /// kome が拒めば [`Halt`]。
    fn signal(&mut self, process: ProcessId, object: ObjectId, value: u64) -> Result<(), Halt>;

    /// `process` の `object` の保持を一つ減らす。
    ///
    /// # Errors
    ///
    /// kome が拒めば [`Halt`]。
    fn release(&mut self, process: ProcessId, object: ObjectId) -> Result<(), Halt>;

    /// `process` のメモリの `at` に書く。
    ///
    /// # Errors
    ///
    /// 書けなければ [`Halt`]。
    fn write(&mut self, process: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt>;
}

/// 呼び出しを進める所の触る外の世界: 知らせる先と、パイプの表と、完了ポート。
pub trait World: Reach {
    /// 名前のパイプの名前の型。
    type Name: PartialEq + Clone;

    /// パイプの表。
    fn pipes(&mut self) -> &mut Pipes<Self::Name>;

    /// `process` の完了ポート `port` に知らせを積む。
    ///
    /// # Errors
    ///
    /// 起こせなければ [`Halt`]。
    fn post(&mut self, process: ProcessId, port: PortKey, packet: Packet) -> Result<(), Halt>;
}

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
    world.write(process, later.notice.base, &words(later.width, status.code(), count)).map_err(lost)?;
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
pub fn report<W: World + ?Sized>(world: &mut W, (current, process): (ProcessId, ProcessId), later: &Later, (count, status): (u32, Status)) -> Result<(), Halt> {
    let Some(binding) = later.port else { return Ok(()) };
    let packet = Packet { key: binding.key, overlapped: later.notice.base.get(), status, count };
    if current != process {
        world.pipes().outbox.push((process, binding.port, packet));
        return Ok(());
    }
    world.post(process, binding.port, packet)
}

/// 済んだ非同期の要求を知らせ、持っていたイベントを放す。終わったプロセスの要求は捨てる。
fn finished<W: World + ?Sized>(world: &mut W, (current, process): (ProcessId, ProcessId), later: &Later, done: Done) -> Result<(), Halt> {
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

/// つながり `key` の呼び出しを進め、済んだものを知らせて待っているスレッドを起こす。`me` は今呼んでいる (待っていない) スレッド。
///
/// # Errors
///
/// 知らせられなければ [`Halt`]。
///
/// # 契約
/// - 後: 進められる呼び出しを全て済ませ、`me` の他のスレッドを済んだ順に起こす。終わったプロセスのスレッドは起こさない。サーバーが切ればクライアントの端は外れ、両方の端が無くなればつながりを忘れる @test(no_request_is_lost_or_told_twice) @test(sake::guests pipe::the_default_host_matches_windows)
pub fn advance<W: World + ?Sized>(world: &mut W, key: LinkKey, (current, me): (ProcessId, Option<ThreadId>)) -> Result<(), Halt> {
    let Some(pipe) = world.pipes().links.get_mut(&key) else { return Ok(()) };
    for (ticket, done) in pipe.link.settle() {
        let Some(asker) = world.pipes().askers.remove(&ticket) else { continue };
        if let Some(request) = asker.later {
            finished(world, (current, asker.process), &request, done)?;
            continue;
        }
        if !world.alive(asker.process) {
            continue;
        }
        if let Some(after) = asker.after {
            apply(world, after, &done)?;
        }
        world.pipes().done.insert(asker.thread, done);
        if Some(asker.thread) != me {
            let signal = asker.signal.ok_or(Halt::Broken(Broken::State("待っているスレッドを起こす合図が無い")))?;
            world.signal(asker.process, signal, 1)?;
        }
    }
    let pipes = world.pipes();
    let Some(pipe) = pipes.links.get_mut(&key) else { return Ok(()) };
    match pipe.link.stage() {
        Stage::Listening | Stage::Disconnected => {
            pipe.client = None;
            pipe.caller = None;
        }
        Stage::Connected | Stage::Closing => {}
    }
    let name = if pipes.waiters.is_empty() { None } else { pipe.name.clone() };
    if !pipe.served && pipe.client.is_none() {
        pipes.links.remove(&key);
    }
    match name {
        Some(name) => stir(world, &name),
        None => Ok(()),
    }
}

/// `name` のパイプの段階か数が変わった。空いたか無くなったら、待っている全てのスレッドを起こす。
///
/// # Errors
///
/// 起こせなければ [`Halt`]。
///
/// # 契約
/// - 後: 空きも、名前が無くなることも、待っている全てのスレッドの答えになる @test(waiters_for_a_name_wake_together)
pub fn stir<W: World + ?Sized>(world: &mut W, name: &W::Name) -> Result<(), Halt> {
    let pipes = world.pipes();
    let Some(answer) = pipes.vacancy(name) else { return Ok(()) };
    let mut woken = Vec::new();
    for (thread, waiter) in &pipes.waiters.asleep {
        if waiter.name == *name {
            woken.push((*thread, waiter.process, waiter.signal));
        }
    }
    for (thread, process, signal) in woken {
        let pipes = world.pipes();
        pipes.waiters.asleep.remove(&thread);
        pipes.waiters.told.insert(thread, answer);
        world.signal(process, signal, 1)?;
    }
    Ok(())
}

/// 端 `end` の要求のうち `which` のものを取り消し、取り消した数を返す。
///
/// # Errors
///
/// 知らせられなければ [`Halt`]。
///
/// # 契約
/// - 後: 取り消した要求は STATUS_CANCELLED で済み、後ろに並んでいたものを進める @test(a_finished_request_is_told_where_it_asked)
pub fn cancel<W: World + ?Sized>(world: &mut W, end: EndKey, (current, process): (ProcessId, ProcessId), which: Which) -> Result<usize, Halt> {
    let gone = world.pipes().withdraw(end, process, which);
    for (owner, later) in &gone {
        finished(world, (current, *owner), later, Done::Refused(Status::Cancelled))?;
    }
    if let Some((_, later)) = gone.first() {
        advance(world, later.link, (current, None))?;
    }
    Ok(gone.len())
}

/// 終わったスレッド `thread` の頼んだものを取り消し、並んでいたものを進める。
///
/// # Errors
///
/// 知らせられなければ [`Halt`]。
///
/// # 契約
/// - 後: そのスレッドの待ちも答えも要求も残らない @test(no_request_is_lost_or_told_twice)
pub fn thread_exited<W: World + ?Sized>(world: &mut W, current: ProcessId, thread: ThreadId) -> Result<(), Halt> {
    for (end, process) in world.pipes().requested(thread) {
        cancel(world, end, (current, process), Which::Thread(thread))?;
    }
    for key in world.pipes().forget(thread) {
        advance(world, key, (current, None))?;
    }
    Ok(())
}

/// 端のハンドルを一つ閉じる。
///
/// # Errors
///
/// 端が無いか、知らせられなければ [`Halt`]。
///
/// # 契約
/// - 後: 最後のハンドルなら端を閉じ、相手の呼び出しを進めて、端の合図を放す @test(no_request_is_lost_or_told_twice)
pub fn close<W: World + ?Sized>(world: &mut W, current: ProcessId, end: EndKey) -> Result<(), Halt> {
    let (key, lamp) = world.pipes().closed(end).map_err(Halt::Broken)?;
    if let Some(key) = key {
        advance(world, key, (current, None))?;
    }
    match lamp {
        Some(lamp) if world.alive(lamp.process) => world.release(lamp.process, lamp.object),
        Some(_) | None => Ok(()),
    }
}

/// `sake run` の標準入力のパイプに `bytes` を足して読み手を進める。パイプが無ければ偽。
///
/// # Errors
///
/// 知らせられなければ [`Halt`]。
///
/// # 契約
/// - 後: 読み手がいれば、足した分を受け取らせる @test(the_input_reaches_its_reader)
pub fn feed_input<W: World + ?Sized>(world: &mut W, current: ProcessId, bytes: &[u8]) -> Result<bool, Halt> {
    let pipes = world.pipes();
    let Some(key) = pipes.input else { return Ok(false) };
    let Some(pipe) = pipes.links.get_mut(&key) else { return Ok(false) };
    pipe.link.feed(bytes);
    advance(world, key, (current, None))?;
    Ok(true)
}

/// 標準入力の書く側を閉じる。
///
/// # Errors
///
/// 知らせられなければ [`Halt`]。
///
/// # 契約
/// - 後: 読み手は残りを読むと ERROR_BROKEN_PIPE。もう一度呼んでも何もしない @test(the_input_reaches_its_reader)
pub fn close_input<W: World + ?Sized>(world: &mut W, current: ProcessId) -> Result<(), Halt> {
    let pipes = world.pipes();
    let Some(key) = pipes.input.take() else { return Ok(()) };
    let Some(pipe) = pipes.links.get_mut(&key) else { return Ok(()) };
    pipe.link.close(Side::Client);
    advance(world, key, (current, None))
}
