//! 非同期 (FILE_FLAG_OVERLAPPED) の端の要求と、端そのものの合図。
//!
//! 非同期の端の OVERLAPPED の要求は呼んだスレッドを待たせない。済まなければ ERROR_IO_PENDING を返し、済んだ呼び出しの
//! 答え ([`Done`]) は、後で頼んだプロセスのバッファと OVERLAPPED へ書いて、イベントを (無ければ端を) シグナルにする。
//! 端の合図は、同期の端にもある (Windows 実機 guest/npasync.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use kome::{ObjectId, ProcessId, ProcessPhase, SignalMode, SignalOp, SignalSpec, ThreadId};

use sake_kernel32_core::pipe::link::{Done, Work};
use super::{Asker, EndKey, LinkKey, Pipes, advance, short};
use crate::end::{End, or_limit};
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::env::Env;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::notice::Notice;
use crate::win::kernel32::overlapped::{self, Quiet, Status, words};
use crate::win::kernel32::ports::{self, Binding, Packet};
use crate::win::word::Word;
use crate::win::state;

/// 名前のパイプの端の合図。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Lamp {
    /// kome の合図。
    #[save(1)]
    object: ObjectId,
    /// 合図を持つプロセス (端を作ったか開いたプロセス)。
    #[save(2)]
    pub process: ProcessId,
    /// FILE_FLAG_OVERLAPPED の端か。
    #[save(3)]
    pub overlapped: bool,
}

/// 呼び出しが済んだときに端の合図にする値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct After {
    #[save(1)]
    lamp: Lamp,
    /// 成功したときの値 (`None` は変えない)。
    #[save(2)]
    value: Option<u32>,
}

/// 後で結果を書く要求。
#[derive(Clone, Copy, Debug, Save)]
pub struct Later {
    /// 要求を頼んだ端。
    #[save(1)]
    pub end: EndKey,
    /// その端のつながり。
    #[save(2)]
    pub link: LinkKey,
    /// OVERLAPPED とイベント。
    #[save(3)]
    pub notice: Notice,
    /// 読み込む先 (読まない要求は 0)。
    #[save(4)]
    pub buffer: Va,
    /// 端の合図。
    #[save(5)]
    pub lamp: Lamp,
    /// 頼んだプログラムの番地の幅。
    #[save(6)]
    pub width: Word,
    /// 済んだら知らせる完了ポート (イベントの下位のビットが立っていれば無し)。
    #[save(7, absent = None)]
    pub port: Option<Binding>,
    /// 頼んだ時に消えていた知らせ。
    #[save(8, absent = Quiet::default())]
    pub quiet: Quiet,
}

/// 呼び出し `work` が成功したときの、端の合図の値 (`None` は変えない)。OVERLAPPED の無い呼び出しの規則。
///
/// # 契約
/// - 後: 読み書きは非同期の端だけがシグナル、流しきりは同期の端だけがシグナル、問い合わせと読み方の変更はシグナル、覗き見・切断・つなぎ・往復は同期の端がシグナルで非同期の端がシグナルでない @test(signals_follow_the_measured_table)
#[must_use]
pub(super) const fn after(overlapped: bool, work: &Work) -> Option<u32> {
    match work {
        Work::Read(_) | Work::Write(_) => if overlapped { Some(1) } else { None },
        Work::Flush => if overlapped { None } else { Some(1) },
        Work::Reshape(_) | Work::Look => Some(1),
        Work::Peek(_) | Work::Disconnect | Work::Connect | Work::Trade(..) => Some(if overlapped { 0 } else { 1 }),
    }
}

/// 端の合図を作る。
///
/// # 契約
/// - 拒む: 合図を作れなければ `End`
/// - 後: 非同期の端はシグナルでなく、同期の端はシグナル @test(sake::guests npasync::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kome の資源の作成に従う
pub fn lamp(ctx: &mut Ctx<'_, '_, Kernel32>, overlapped: bool) -> Result<Lamp, End> {
    let process = ctx.process();
    let spec = SignalSpec::new(SignalMode::Keep, 1).starting_at(u64::from(!overlapped));
    let object = or_limit(ctx.env().kernel.create_object(process, spec))?.map_err(End::Limit)?;
    Ok(Lamp { object, process, overlapped })
}

impl Lamp {
    /// `process` が持つ合図なら、その合図。
    ///
    /// # 契約
    /// - 後: 持つプロセスが `process` なら `Some` @test(sake::guests npasync::the_default_host_matches_windows)
    pub(super) fn held_by(self, process: ProcessId) -> Option<ObjectId> {
        (self.process == process).then_some(self.object)
    }

    /// 合図を `value` にする。持つプロセスが終わっていれば、待てる者がいないので何もしない。
    ///
    /// # 契約
    /// - 拒む: 合図を送れなければ `End`
    /// - 後: 持つプロセスが生きていれば、合図は `value` @test(sake::guests npasync::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 何も変えない
    pub fn set(self, env: &mut Env<'_>, value: u32) -> Result<(), End> {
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
    /// - 変える: env
    /// - 失敗: 何も変えない
    pub(super) fn release(self, env: &mut Env<'_>) -> Result<(), End> {
        if env.kernel.process_phase(self.process) == Ok(ProcessPhase::Alive) {
            env.kernel.release_object(self.process, self.object)?;
        }
        Ok(())
    }
}

impl After {
    /// 呼び出しが `done` で済んだときの合図。
    ///
    /// # 契約
    /// - 拒む: 合図を送れなければ `End`
    /// - 後: 断られた呼び出しはシグナルでなく、他は覚えた値 @test(sake::guests npasync::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 何も変えない
    pub fn apply(self, env: &mut Env<'_>, done: &Done) -> Result<(), End> {
        let value = if matches!(done, Done::Refused(_) | Done::Failed(_)) { Some(0) } else { self.value };
        match value {
            Some(value) => self.lamp.set(env, value),
            None => Ok(()),
        }
    }

    /// 端の合図 `lamp` の、呼び出し `work` の後の値。
    ///
    /// # 契約
    /// - 後: 成功したときの値は [`after`] @test(sake::guests npasync::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(lamp: Lamp, work: &Work) -> After {
        After { lamp, value: after(lamp.overlapped, work) }
    }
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
/// - 変える: env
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
/// - 変える: dll, env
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
/// - 変える: dll, env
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

/// 取り消す要求の選び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    /// このスレッドの頼んだ全て (CancelIo)。
    Thread(ThreadId),
    /// 呼んだプロセスの、この番地の OVERLAPPED の要求 (CancelIoEx)。
    Overlapped(Va),
    /// 呼んだプロセスの全て (CancelIoEx の NULL)。
    All,
}

impl Pipes {
    /// 端 `end` の結んだポートと、消した知らせ。
    ///
    /// # 契約
    /// - 後: 開いていなければどちらも無し @test(sake::guests npport::the_default_host_matches_windows)
    pub fn noticed(&self, end: EndKey) -> (Option<Binding>, Quiet) {
        self.ends.get(&end).map(|open| (open.bound, open.quiet)).absent_with(Absent::NotFound, Default::default)
    }

    /// 端 `end` の、`process` の済んでいない要求のうち `which` のものを外して返す。
    ///
    /// # 契約
    /// - 後: 返した要求は頼み手の表にも、つながりの待ちにも残らない。頼んだ順 @test(sake::guests npasync::the_default_host_matches_windows)
    /// - 変える: self
    fn withdraw(&mut self, end: EndKey, process: ProcessId, which: Which) -> Vec<(ProcessId, Later)> {
        let wanted = |asker: &Asker| {
            asker.process == process
                && asker.later.is_some_and(|later| {
                    later.end == end
                        && match which {
                            Which::Thread(thread) => asker.thread == thread,
                            Which::Overlapped(at) => later.notice.base == at,
                            Which::All => true,
                        }
                })
        };
        let mut chosen = Vec::new();
        for (ticket, asker) in &self.askers {
            if wanted(asker) {
                chosen.push(*ticket);
            }
        }
        let mut gone = Vec::new();
        for ticket in chosen {
            let Some(asker) = self.askers.remove(&ticket) else { continue };
            let Some(later) = asker.later else { continue };
            if let Some(pipe) = self.links.get_mut(&later.link) {
                pipe.link.cancel(ticket);
            }
            gone.push((asker.process, later));
        }
        gone
    }
}

/// 端 `end` の要求のうち `which` のものを取り消し、取り消した数を返す。
///
/// # 契約
/// - 拒む: [`finished`] の拒むもの
/// - 後: 取り消した要求は STATUS_CANCELLED で済み、後ろに並んでいたものを進める @test(sake::guests npasync::the_default_host_matches_windows)
/// - 変える: dll, env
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

#[cfg(test)]
mod tests {
    use super::after;
    use sake_kernel32_core::pipe::link::{Mode, Work};

    #[test]
    fn signals_follow_the_measured_table() {
        let table = [
            (Work::Read(1), [None, Some(1)]),
            (Work::Write(Vec::new()), [None, Some(1)]),
            (Work::Flush, [Some(1), None]),
            (Work::Look, [Some(1), Some(1)]),
            (Work::Reshape(Mode::default()), [Some(1), Some(1)]),
            (Work::Peek(1), [Some(1), Some(0)]),
            (Work::Disconnect, [Some(1), Some(0)]),
            (Work::Connect, [Some(1), Some(0)]),
        ];
        for (work, expected) in table {
            assert_eq!([after(false, &work), after(true, &work)], expected, "{work:?}");
        }
    }
}
