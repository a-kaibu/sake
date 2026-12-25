//! 完了ポート (kernel32 の `CreateIoCompletionPort`・`GetQueuedCompletionStatus`・`GetQueuedCompletionStatusEx`・
//! `PostQueuedCompletionStatus`)。
//!
//! ポートは知らせの列と、待つスレッドの積み重ね (後から待ったものを先に起こす) と、知らせを受けて動いているスレッドの数を持つ。
//! 動いている数が作った時の上限に届いている間は知らせを渡さず、受けたスレッドが別のことを待つと次のスレッドへ渡す (Windows 実機:
//! guest/iocp.golden の woken・limit)。起こすのには、番地ごとの列 ([`super::park`]) と同じスレッドごとの合図を使う。

use sake_save::Save;
use crate::win::args::{Bool32, DataLength, Millis, Number};
use sake_ordered::BTreeMap;
use std::collections::VecDeque;

use kome::{ObjectId, ProcessId, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode, WaitOutcome, WaitStart};

use crate::end::{End, or_limit};
use crate::guest::{Va, host_len};
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::ctx::Ctx;
use crate::win::error::{INVALID_HANDLE_VALUE, WinError};
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::apc::{Delivered, listen};
use crate::win::kernel32::affinity::PROCESSORS;
use crate::win::kernel32::overlapped::{self, Status, Unbound};
use crate::win::kernel32::park;
use crate::win::kernel32::pipe::{EndKey, later};
use crate::svc::files::FileKey;
use crate::win::kernel32::wait::deadline_after;
use crate::win::{Env, Pending, Reply, state};

/// 関数の表。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "CreateIoCompletionPort", create_io_completion_port),
    api!(Kernel32, "GetQueuedCompletionStatus", get_queued_completion_status),
    api!(Kernel32, "GetQueuedCompletionStatusEx", get_queued_completion_status_ex),
    api!(Kernel32, "PostQueuedCompletionStatus", post_queued_completion_status),
];

/// 完了ポートの識別と、そのハンドルを待つ合図。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct PortKey {
    /// 作った順の番号 (使い回さない)。
    #[save(1)]
    number: u32,
    /// 知らせが残る間だけ立つ合図。
    #[save(2)]
    pub(in crate::win) ready: ObjectId,
}

/// ファイルを結んだポートと、知らせに付ける値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::win) struct Binding {
    #[save(1)]
    pub(in crate::win) port: PortKey,
    #[save(2)]
    pub(in crate::win) key: u32,
}

/// 一つの知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::win) struct Packet {
    #[save(1)]
    pub(in crate::win) key: u32,
    /// OVERLAPPED の番地 (頼んだ知らせでは渡された値のまま)。
    #[save(2)]
    pub(in crate::win) overlapped: u32,
    #[save(3)]
    pub(in crate::win) status: Status,
    #[save(4)]
    pub(in crate::win) count: u32,
}

/// 知らせを受ける関数と、受けたものを書く場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Want {
    /// GetQueuedCompletionStatus。
    #[save(1)]
    One {
        /// 転送量を書く場所。
        #[save(1)]
        count: Va,
        /// 結んだ値を書く場所。
        #[save(2)]
        key: Va,
        /// OVERLAPPED の番地を書く場所。
        #[save(3)]
        overlapped: Va,
    },
    /// GetQueuedCompletionStatusEx。
    #[save(2)]
    Many {
        /// OVERLAPPED_ENTRY の並び。
        #[save(1)]
        entries: Va,
        /// 並びの長さ。
        #[save(2)]
        room: u32,
        /// 受けた数を書く場所。
        #[save(3)]
        removed: Va,
    },
}

/// 起こしたスレッドへ渡すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Handed {
    #[save(1)]
    Packet(#[save(1)] Packet),
    /// 待つ間にポートが閉じた。
    #[save(2)]
    Abandoned,
}

/// ポートに付いたスレッド (最後に知らせを求めたポートに、次に別のポートで求めるか終わるまで付く)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Worker {
    #[save(1)]
    port: PortKey,
    /// 動いている (ポートの動いている数に入る) か。
    #[save(2)]
    running: bool,
}

#[derive(Debug, Save)]
struct Port {
    /// 同時に動かす数の上限。
    #[save(1)]
    limit: u32,
    /// 付いて動いているスレッドの数。
    #[save(2)]
    running: u32,
    #[save(3)]
    packets: VecDeque<Packet>,
    /// 待つスレッド (待ち始めた順)。
    #[save(4)]
    waiters: Vec<ThreadId>,
}

/// プロセスの完了ポート。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct Ports {
    #[save(1)]
    next: u32,
    #[save(2)]
    ports: BTreeMap<PortKey, Port>,
    #[save(3)]
    workers: BTreeMap<ThreadId, Worker>,
    #[save(4)]
    handed: BTreeMap<ThreadId, Handed>,
}

/// 待つスレッドへ知らせを一つ渡せるか。
///
/// # 契約
/// - 後: 知らせと待つスレッドがあり、動いている数が上限に届いていなければ真 @kani(port_releases) @test(sake::guests iocp::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
const fn releases(packets: usize, waiters: usize, running: u32, limit: u32) -> bool {
    packets > 0 && waiters > 0 && running < limit
}

/// 作る時に渡した上限 `threads` の、同時に動かす数。
///
/// # 契約
/// - 後: 0 ならゲストに見せる CPU の数、他はそのまま @kani(port_releases) @test(sake::guests iocp::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はゲストの値で、u32 の全ての値をとる
const fn limit_of(threads: u32) -> u32 {
    if threads == 0 { PROCESSORS.count_ones() } else { threads }
}

impl Ports {
    /// どのスレッドもポートに付いていない (スレッドの待ちを数えなくてよい) か。
    ///
    /// # 契約
    /// - 後: 付いたスレッドが無ければ真 @test(the_newest_waiter_takes_the_packet)
    pub(in crate::win) const fn idle(&self) -> bool {
        self.workers.is_empty()
    }

    /// 上限 `limit`、ハンドルの合図 `ready` の新しいポート。
    ///
    /// # 契約
    /// - 後: 知らせも待つスレッドも無いポートの鍵 @test(the_newest_waiter_takes_the_packet)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 上限はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Ports, u32, ObjectId) -> PortKey)]
    fn insert(&mut self, limit: u32, ready: ObjectId) -> PortKey {
        let key = PortKey { number: self.next, ready };
        self.next = self.next.wrapping_add(1);
        self.ports.insert(key, Port { limit, running: 0, packets: VecDeque::new(), waiters: Vec::new() });
        key
    }

    /// ポート `key` の、渡せるだけの知らせを待つスレッドへ渡す。
    ///
    /// # 契約
    /// - 後: [`releases`] の間、最も後から待ったスレッドへ最も古い知らせを渡して動いている数に入れ、渡したスレッドを渡した順に返す @test(the_newest_waiter_takes_the_packet) @test(a_full_port_waits_for_a_worker_to_block)
    /// - 変える: self
    fn release(&mut self, key: PortKey) -> Vec<ThreadId> {
        let mut woken = Vec::new();
        let Some(port) = self.ports.get_mut(&key) else { return woken };
        while releases(port.packets.len(), port.waiters.len(), port.running, port.limit) {
            let (Some(thread), Some(packet)) = (port.waiters.pop(), port.packets.pop_front()) else { break };
            port.running = port.running.saturating_add(1);
            self.workers.insert(thread, Worker { port: key, running: true });
            self.handed.insert(thread, Handed::Packet(packet));
            woken.push(thread);
        }
        woken
    }

    /// 付いたポートでスレッド `thread` が動くのをやめる (別のことを待つ、または次の知らせを求める)。
    ///
    /// # 契約
    /// - 後: 動いていたなら付いたポートの動いている数を一つ減らし、[`Ports::release`] の起こすスレッドを返す。他は何もせず空 @test(a_full_port_waits_for_a_worker_to_block)
    /// - 変える: self
    fn stops(&mut self, thread: ThreadId) -> Vec<ThreadId> {
        let Some(worker) = self.workers.get_mut(&thread).filter(|worker| worker.running) else { return Vec::new() };
        worker.running = false;
        let key = worker.port;
        if let Some(port) = self.ports.get_mut(&key) {
            port.running = port.running.saturating_sub(1);
        }
        self.release(key)
    }

    /// 付いたポートでスレッド `thread` がまた動き出す (上限は見ない)。
    ///
    /// # 契約
    /// - 後: 付いていて動いていなければ、ポートの動いている数を一つ増やす @test(a_full_port_waits_for_a_worker_to_block)
    /// - 変える: self
    pub(in crate::win) fn runs(&mut self, thread: ThreadId) {
        if let Some(worker) = self.workers.get_mut(&thread).filter(|worker| !worker.running) {
            worker.running = true;
            if let Some(port) = self.ports.get_mut(&worker.port) {
                port.running = port.running.saturating_add(1);
            }
        }
    }

    /// スレッド `thread` がポート `key` に知らせを求める。
    ///
    /// # 契約
    /// - 後: 前のポートで動くのをやめて (同じポートなら次の知らせを他へ渡さずに) `key` に付く。知らせがあり上限に届いていなければ最も古い知らせを受けて動き、他は `None` で動いていないまま。別のポートで起こしたスレッドも返す @test(the_newest_waiter_takes_the_packet) @test(a_full_port_waits_for_a_worker_to_block)
    /// - 変える: self
    fn ask(&mut self, thread: ThreadId, key: PortKey) -> (Option<Packet>, Vec<ThreadId>) {
        let same = self.workers.get(&thread).is_some_and(|worker| worker.port == key);
        let mut woken = Vec::new();
        if same {
            if self.workers.get(&thread).is_some_and(|worker| worker.running)
                && let Some(port) = self.ports.get_mut(&key)
            {
                port.running = port.running.saturating_sub(1);
            }
        } else {
            woken = self.stops(thread);
        }
        let Some(port) = self.ports.get_mut(&key) else { return (None, woken) };
        let packet = if port.running < port.limit { port.packets.pop_front() } else { None };
        if packet.is_some() {
            port.running = port.running.saturating_add(1);
        }
        self.workers.insert(thread, Worker { port: key, running: packet.is_some() });
        (packet, woken)
    }

    /// 時間切れか、手続きを積まれて中断したスレッド `thread` がポート `key` で待つのをやめて、また動き出す。
    ///
    /// # 契約
    /// - 後: 待っていたなら待つものから外し、付いたポートで動いている数に入れて真。待っていなければ何もせずに偽 @test(a_waiter_that_gives_up_runs_again)
    /// - 変える: self
    pub(super) fn leave(&mut self, thread: ThreadId, key: PortKey) -> bool {
        let Some(port) = self.ports.get_mut(&key) else { return false };
        let before = port.waiters.len();
        port.waiters.retain(|waiter| *waiter != thread);
        if port.waiters.len() == before {
            return false;
        }
        self.runs(thread);
        true
    }

    /// 終わったスレッドを忘れる。
    ///
    /// # 契約
    /// - 後: `thread` はどのポートにも付かず待っていない。動いていたなら [`Ports::release`] の起こすスレッドを返す。渡して受けられなかった知らせはポートの先頭へ戻す @test(an_ended_worker_makes_room)
    /// - 変える: self
    fn forget(&mut self, thread: ThreadId) -> Vec<ThreadId> {
        let Some(worker) = self.workers.get(&thread).copied() else { return Vec::new() };
        if let Some(port) = self.ports.get_mut(&worker.port) {
            port.waiters.retain(|waiter| *waiter != thread);
            if let Some(Handed::Packet(packet)) = self.handed.get(&thread).copied() {
                port.packets.push_front(packet);
            }
        }
        self.handed.remove(&thread);
        let woken = self.stops(thread);
        self.workers.remove(&thread);
        woken
    }

    /// ポート `key` を消す。
    ///
    /// # 契約
    /// - 拒む: 無いポートなら `None`
    /// - 後: 残った知らせを捨て、付いたスレッドを離し、待つスレッドに終わりを渡して、起こすスレッドを返す @test(closing_wakes_every_waiter)
    /// - 変える: self
    fn remove(&mut self, key: PortKey) -> Option<Vec<ThreadId>> {
        let port = self.ports.remove(&key)?;
        self.workers.retain(|_, worker| worker.port != key);
        for thread in &port.waiters {
            self.handed.insert(*thread, Handed::Abandoned);
        }
        Some(port.waiters)
    }
}

/// 起こすスレッド `threads` の合図を立てる。
///
/// # 契約
/// - 拒む: 合図の無いスレッドか、kome の失敗なら `End`
/// - 後: 全ての合図の数が 1 @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 途中まで立てて止まる
#[flux_rs::spec(fn(&Kernel32, ProcessId, &mut Env, &[ThreadId]) -> Result<(), End>)]
fn wake(kernel32: &Kernel32, process: ProcessId, env: &mut Env<'_>, threads: &[ThreadId]) -> Result<(), End> {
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
/// - 変える: env
/// - 失敗: 何も変えない
fn show(kernel32: &Kernel32, process: ProcessId, env: &mut Env<'_>, key: PortKey) -> Result<(), End> {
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
/// - 変える: kernel32, env
/// - 失敗: 変えうる kernel32, env — 起こす途中で止まる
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
/// - 変える: kernel32, env
/// - 失敗: 変えうる kernel32, env — 起こす途中で止まる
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

/// ポート `port` に知らせ `packet` を積む。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 閉じたポートなら何もしない。他は列の終わりに積み、渡せれば待つスレッドを起こす @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 積んだ後で起こせずに止まる
pub(super) fn post(ctx: &mut Ctx<'_, '_, Kernel32>, port: PortKey, packet: Packet) -> Result<(), End> {
    let process = ctx.process();
    let (dll, _, env) = ctx.parts();
    post_in(dll, process, env, port, packet)
}

/// プロセス `process` のポート `port` に知らせ `packet` を積む。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`post`] と同じ @test(sake::guests npport::the_default_host_matches_windows)
/// - 変える: kernel32, env
/// - 失敗: 変えうる kernel32, env — 積んだ後で起こせずに止まる
pub(in crate::win) fn post_in(kernel32: &mut Kernel32, process: ProcessId, env: &mut Env<'_>, port: PortKey, packet: Packet) -> Result<(), End> {
    let Some(entry) = kernel32.ports.ports.get_mut(&port) else { return Ok(()) };
    entry.packets.push_back(packet);
    let woken = kernel32.ports.release(port);
    announce(kernel32, process, env, port, &woken)
}

/// ゲストがポート `port` のハンドルを閉じた。
///
/// # 契約
/// - 拒む: 無いポートなら内部の不変条件の違反。kome の失敗なら `End`
/// - 後: ポートを消し、待つスレッドを ERROR_ABANDONED_WAIT_0 で起こす @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 消した後で起こせずに止まる
pub(super) fn close(ctx: &mut Ctx<'_, '_, Kernel32>, port: PortKey) -> Result<(), End> {
    let process = ctx.process();
    let (dll, _, env) = ctx.parts();
    let woken = dll.ports.remove(port).ok_or(state("閉じる完了ポートが無い"))?;
    wake(dll, process, env, &woken)?;
    env.kernel.release_object(process, port.ready)?;
    Ok(())
}

/// ハンドル `handle` の指すポート。
///
/// # 契約
/// - 拒む: ポートでないものと無いハンドルは `None`
/// - 後: ポートの鍵 @test(sake::guests iocp::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはゲストの値で、u32 の全ての値をとる
fn port_of(ctx: &Ctx<'_, '_, Kernel32>, handle: u32) -> Option<PortKey> {
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Port(port)) => Some(port),
        Some(_) | None => None,
    }
}

/// `CreateIoCompletionPort(ファイル, ポート, 値, 上限)`。
///
/// # 契約
/// - 拒む: [`overlapped::file_of`] の拒むもの。ハンドルか合図が尽きれば `Limit`
/// - 後: ファイルが INVALID_HANDLE_VALUE なら新しいポート (ポートを渡せば ERROR_INVALID_PARAMETER)。他はファイルでないものを ERROR_INVALID_HANDLE、FILE_FLAG_OVERLAPPED でないか、もう結んだファイルを ERROR_INVALID_PARAMETER、ポートでないものを ERROR_INVALID_HANDLE で 0 とし、ファイルを渡したポートか新しいポートに結んでそのハンドルを返す。成功しても最後のエラーは変えない @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ポートを作った後でハンドルが尽きて止まる
/// - 順序: ファイルを確かめてからポートを確かめる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Handle, Number, Number)) -> Result<Reply, End>)]
fn create_io_completion_port(ctx: &mut Ctx<'_, '_, Kernel32>, (file, port, key, threads): (Handle, Handle, Number, Number)) -> Result<Reply, End> {
    if file.0 == INVALID_HANDLE_VALUE {
        if port.0 != 0 {
            return ctx.fail(WinError::INVALID_PARAMETER, 0);
        }
        let (handle, _) = create(ctx, threads.0)?;
        return Ok(Reply::Return(handle.0));
    }
    let bound = match ctx.core().handles.get(file) {
        Some(Object::Pipe(end)) => Bindee::Pipe(end),
        _ => match overlapped::file_of(ctx, "CreateIoCompletionPort", file.0)? {
            Some(key) => Bindee::File(key),
            None => return ctx.fail(WinError::INVALID_HANDLE, 0),
        },
    };
    let able = match bound {
        Bindee::Pipe(end) => later::bindable(ctx, end)?,
        Bindee::File(key) => overlapped::bindable(ctx, key),
    };
    match able {
        Ok(()) => {}
        Err(Unbound::Synchronous | Unbound::Bound) => return ctx.fail(WinError::INVALID_PARAMETER, 0),
    }
    let (handle, port) = if port.0 == 0 {
        create(ctx, threads.0)?
    } else {
        let Some(known) = port_of(ctx, port.0) else { return ctx.fail(WinError::INVALID_HANDLE, 0) };
        (port, known)
    };
    let binding = Binding { port, key: key.0 };
    match bound {
        Bindee::Pipe(end) => later::bind(ctx, end, binding),
        Bindee::File(file) => overlapped::bind(ctx, file, binding),
    }
    Ok(Reply::Return(handle.0))
}

/// ポートに結ぶもの。
#[derive(Clone, Copy)]
enum Bindee {
    File(FileKey),
    Pipe(EndKey),
}

/// 新しいポートとそのハンドルを作る。
///
/// # 契約
/// - 拒む: 合図かハンドルが尽きれば `Limit`
/// - 後: 上限が [`limit_of`] の空のポートとそのハンドル @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルが尽きれば、作ったポートが残ったまま止まる (止まった実行は再開しない)
///
/// 篩型で絞らない: 上限はゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<(Handle, PortKey), End>)]
fn create(ctx: &mut Ctx<'_, '_, Kernel32>, threads: u32) -> Result<(Handle, PortKey), End> {
    let process = ctx.process();
    let made = or_limit(ctx.env().kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1)))?;
    let ready = made.map_err(End::Limit)?;
    let port = ctx.dll_mut().ports.insert(limit_of(threads), ready);
    let handle = ctx.parts().1.handles.insert(Object::Port(port)).ok_or(End::Limit(kome::Resource::HostMemory))?;
    Ok((handle, port))
}

/// `PostQueuedCompletionStatus(ポート, 転送量, 値, OVERLAPPED)`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: ポートでなければ ERROR_INVALID_HANDLE で FALSE。他は渡された値のままの知らせを積み、最後のエラーを変えずに TRUE @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 積んだ後で起こせずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Number, Number, Va)) -> Result<Reply, End>)]
fn post_queued_completion_status(ctx: &mut Ctx<'_, '_, Kernel32>, (port, count, key, overlapped): (Handle, Number, Number, Va)) -> Result<Reply, End> {
    let Some(port) = port_of(ctx, port.0) else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    post(ctx, port, Packet { key: key.0, overlapped: overlapped.get(), status: Status::Success, count: count.0 })?;
    Ok(Reply::Return(TRUE))
}

/// `GetQueuedCompletionStatus(ポート, 転送量, 値, OVERLAPPED, ミリ秒)`。
///
/// # 契約
/// - 拒む: [`receive`] の拒むもの
/// - 後: [`receive`] の答え @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`receive`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, Va, Va, Millis)) -> Result<Reply, End>)]
fn get_queued_completion_status(ctx: &mut Ctx<'_, '_, Kernel32>, (port, count, key, overlapped, millis): (Handle, Va, Va, Va, Millis)) -> Result<Reply, End> {
    receive(ctx, port.0, Want::One { count, key, overlapped }, (millis.0, Bool32(FALSE)))
}

/// `GetQueuedCompletionStatusEx(ポート, 並び, 長さ, 受けた数, ミリ秒, 警告可能)`。
///
/// # 契約
/// - 拒む: [`receive`] の拒むもの
/// - 後: 長さ 0 は ERROR_INVALID_PARAMETER で FALSE (受けた数は書かない)。他は [`receive`] の答え @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`receive`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Va, Millis, Bool32)) -> Result<Reply, End>)]
fn get_queued_completion_status_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (port, entries, room, removed, millis, alertable): (Handle, Va, DataLength, Va, Millis, Bool32)) -> Result<Reply, End> {
    if room.0 == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    receive(ctx, port.0, Want::Many { entries, room: room.0, removed }, (millis.0, alertable))
}

/// ポート `handle` の知らせを受けるか、`millis` ミリ秒まで待つ。
///
/// # 契約
/// - 拒む: 起こす合図か待ちを作れなければ `Limit`
/// - 後: ポートでなければ ERROR_INVALID_HANDLE の [`refuse`]。受けられる知らせがあれば [`deliver`]。無ければ、`alertable` が 0 でなく積まれた手続きがあればそれを呼んで [`alerted`] @test(sake::guests apcwait::the_default_host_matches_windows)、0 ミリ秒ならすぐ時間切れの [`refuse`]、他は待たせる @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちに加えた後で止まる
/// - 順序: 待つスレッドに加えてから待ち始める
///
/// 篩型で絞らない: ハンドルとミリ秒はゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, Want, (u32, Bool32)) -> Result<Reply, End>)]
fn receive(ctx: &mut Ctx<'_, '_, Kernel32>, handle: u32, want: Want, (millis, alertable): (u32, Bool32)) -> Result<Reply, End> {
    let Some(port) = port_of(ctx, handle) else { return refuse(ctx, want, Refusal::NoPort) };
    let (process, thread) = (ctx.process(), ctx.thread());
    let (dll, _, env) = ctx.parts();
    let before = dll.ports.workers.get(&thread).map(|worker| worker.port);
    let (packet, woken) = dll.ports.ask(thread, port);
    wake(dll, process, env, &woken)?;
    if let Some(before) = before {
        show(dll, process, env, before)?;
    }
    if let Some(packet) = packet {
        return deliver(ctx, port, want, packet);
    }
    let alert = match listen(ctx, alertable, Delivered::Received(want)) {
        Ok(alert) => alert,
        Err(reply) => {
            ctx.dll_mut().ports.runs(thread);
            return Ok(reply);
        }
    };
    if millis == 0 {
        ctx.dll_mut().ports.runs(thread);
        return refuse(ctx, want, Refusal::TimedOut);
    }
    let deadline = deadline_after(&ctx.core().periods, ctx.now(), millis);
    let signal = park::signal_of(ctx, thread)?;
    if let Some(port) = ctx.dll_mut().ports.ports.get_mut(&port) {
        port.waiters.push(thread);
    }
    match or_limit(ctx.env().kernel.wait(thread, &[signal], WaitMode::Any, deadline, alert.interruptible()))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Port { port, want })),
        Ok(WaitStart::Done(outcome)) => woken_by(ctx, thread, port, want, outcome),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// 知らせの待ちが解けた。
///
/// # 契約
/// - 拒む: 合図か時間切れの他で解けたか、時間切れのスレッドがポートで待っていないか、起こされたのに渡されたものが無ければ内部の不変条件の違反
/// - 後: 渡された知らせなら [`deliver`]。ポートが閉じたか時間切れなら [`refuse`] (時間切れのスレッドは待つものから外れ、ポートに付いて動く) @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待つものから外した後で止まる
pub(in crate::win) fn woken_by(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId, port: PortKey, want: Want, outcome: WaitOutcome) -> Result<Reply, End> {
    match outcome {
        WaitOutcome::Signaled { .. } => match ctx.dll_mut().ports.handed.remove(&thread) {
            Some(Handed::Packet(packet)) => deliver(ctx, port, want, packet),
            Some(Handed::Abandoned) => refuse(ctx, want, Refusal::Abandoned),
            None => Err(state("起こされたスレッドに渡された知らせが無い")),
        },
        WaitOutcome::TimedOut => {
            let ports = &mut ctx.dll_mut().ports;
            if !ports.leave(thread, port) {
                return Err(state("時間切れのスレッドがポートで待っていない"));
            }
            refuse(ctx, want, Refusal::TimedOut)
        }
        WaitOutcome::AllSignaled | WaitOutcome::Interrupted => Err(state("知らせの待ちが合図と時間切れの他で解けた")),
    }
}

/// 知らせを受けられなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refusal {
    /// ポートのハンドルでない。
    NoPort,
    TimedOut,
    /// 待つ間にポートが閉じた。
    Abandoned,
    /// 積まれた手続きを呼んで解けた。
    Alerted,
}

/// 積まれた手続きを呼び終えた、知らせを受ける関数の答え。
///
/// # 契約
/// - 拒む: [`refuse`] の拒むもの
/// - 後: [`Refusal::Alerted`] の [`refuse`] @test(sake::guests apcwait::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`refuse`] の失敗
pub(in crate::win) fn alerted(ctx: &mut Ctx<'_, '_, Kernel32>, want: Want) -> Result<Reply, End> {
    refuse(ctx, want, Refusal::Alerted)
}

/// 知らせを受けられなかった答え。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 一つを受ける関数は OVERLAPPED の番地に NULL を (閉じたポートなら値にも 0 を) 書き、まとめて受ける関数は受けた数に 0 を (ポートでないハンドルなら書かずに)、ERROR_INVALID_HANDLE・WAIT_TIMEOUT・ERROR_ABANDONED_WAIT_0 で FALSE。書けなければ access violation @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書いた後で止まる
fn refuse(ctx: &mut Ctx<'_, '_, Kernel32>, want: Want, refusal: Refusal) -> Result<Reply, End> {
    let zero = 0u32.to_le_bytes();
    let (error, cleared) = match (refusal, want) {
        (Refusal::NoPort, Want::One { overlapped, .. }) => (WinError::INVALID_HANDLE, [Some(overlapped), None]),
        (Refusal::NoPort, Want::Many { .. }) => (WinError::INVALID_HANDLE, [None, None]),
        (Refusal::TimedOut, Want::One { overlapped, .. }) => (WinError::TIMED_OUT, [Some(overlapped), None]),
        (Refusal::TimedOut, Want::Many { removed, .. }) => (WinError::TIMED_OUT, [Some(removed), None]),
        (Refusal::Alerted, Want::One { overlapped, .. }) => (WinError::IO_COMPLETION, [Some(overlapped), None]),
        (Refusal::Alerted, Want::Many { removed, .. }) => (WinError::IO_COMPLETION, [Some(removed), None]),
        (Refusal::Abandoned, Want::One { overlapped, key, .. }) => (WinError::ABANDONED_WAIT, [Some(overlapped), Some(key)]),
        (Refusal::Abandoned, Want::Many { removed, .. }) => (WinError::ABANDONED_WAIT, [Some(removed), None]),
    };
    for at in cleared.into_iter().flatten() {
        if let Err(reply) = ctx.write_or_raise(at, &zero)? {
            return Ok(reply);
        }
    }
    ctx.fail(error, FALSE)
}

/// 受けた知らせ `packet` を書いて答える。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 一つを受ける関数は転送量・値・OVERLAPPED の番地を書き、済んだ知らせなら最後のエラーを変えずに TRUE、失敗の知らせならその最後のエラーで FALSE。まとめて受ける関数は `packet` に続けて残りの知らせを長さまで取り、値・番地・結果の番号・転送量の組を並べて数を書き TRUE。書けなければ access violation @test(sake::guests iocp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列から取った後で止まる
fn deliver(ctx: &mut Ctx<'_, '_, Kernel32>, port: PortKey, want: Want, packet: Packet) -> Result<Reply, End> {
    let process = ctx.process();
    let failure = match want {
        Want::One { count, key, overlapped } => {
            for (at, value) in [(count, packet.count), (key, packet.key), (overlapped, packet.overlapped)] {
                if let Err(reply) = ctx.write_or_raise(at, &value.to_le_bytes())? {
                    return Ok(reply);
                }
            }
            overlapped::last_error(packet.status)
        }
        Want::Many { entries, room, removed } => {
            let mut taken = vec![packet];
            let more = host_len(room.saturating_sub(1));
            if let Some(port) = ctx.dll_mut().ports.ports.get_mut(&port) {
                taken.extend(port.packets.drain(..more.min(port.packets.len())));
            }
            let bytes: Vec<u8> = taken.iter().flat_map(|packet| [packet.key, packet.overlapped, packet.status.code(), packet.count]).flat_map(u32::to_le_bytes).collect();
            let number = u32::try_from(taken.len()).map_err(|_| state("受けた知らせの数"))?;
            for (at, bytes) in [(entries, bytes.as_slice()), (removed, number.to_le_bytes().as_slice())] {
                if let Err(reply) = ctx.write_or_raise(at, bytes)? {
                    return Ok(reply);
                }
            }
            None
        }
    };
    let (dll, _, env) = ctx.parts();
    show(dll, process, env, port)?;
    match failure {
        Some(error) => ctx.fail(error, FALSE),
        None => Ok(Reply::Return(TRUE)),
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
