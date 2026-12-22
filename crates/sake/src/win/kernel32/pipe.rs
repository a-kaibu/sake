//! 名前の無いパイプ (kernel32 の CreatePipe・PeekNamedPipe と、パイプの ReadFile・WriteFile)。
//!
//! 中身と待ちの規則は [`flow`] にある。仕事を済ませた答えは待っているスレッドの分として覚え、スレッドが起きてから自分の
//! バッファへ書く。書いたバイトは済んだときに渡っているので、起きるまでの間に他のスレッドが読んでも混ざらない
//! (Windows 実機 guest/pipe.golden)。

use std::collections::BTreeMap;

use kome::{Deadline, Interruptible, ThreadId, WaitMode, WaitOutcome, WaitStart};
use sake_cpu::exec::Access;

use crate::end::{End, or_limit};
use crate::guest::{Va, host_len};
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::env::Env;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::park::signal_of;
use crate::win::{Core, Pending, Reply, state};

pub mod flow;
use self::flow::{Done, Flow, Side, Work};

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "CreatePipe", create_pipe),
    api!(Kernel32, "PeekNamedPipe", peek_named_pipe),
];

/// 大きさに 0 を渡したパイプに置ける量。
const DEFAULT_ROOM: u32 = 4096;

/// パイプの識別。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PipeKey(u32);

/// パイプの端 (ハンドルの指すもの)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PipeEnd {
    /// パイプ。
    pub key: PipeKey,
    /// どちらの端か。
    pub side: Side,
}

/// 開いているパイプと、待っているスレッドの済んだ答え。
#[derive(Debug, Default)]
pub(in crate::win) struct Pipes {
    /// 開いているパイプ。
    open: BTreeMap<PipeKey, Flow>,
    /// 次の識別。
    next: u32,
    /// 起こしたスレッドが受け取る答え。
    done: BTreeMap<ThreadId, Done>,
}

/// 待っているパイプの読み書きの、答えを書く所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outs {
    /// ReadFile: バッファと転送量。
    Read {
        /// 読み込む先。
        buffer: Va,
        /// 転送量。
        count: Va,
    },
    /// WriteFile: 転送量。
    Write {
        /// 転送量。
        count: Va,
    },
    /// PeekNamedPipe: バッファ・見たバイト数・読める数・残りの数 (0 は書かない)。
    Peek([u32; 4]),
}

impl Pipes {
    /// パイプ `flow` を登録する。
    ///
    /// # 契約
    /// - 後: 使っていない識別で登録し、その識別を返す @test(sake::guests pipe::the_default_host_matches_windows)
    /// - 変える: self.next, self.open
    pub(in crate::win) fn insert(&mut self, flow: Flow) -> PipeKey {
        let key = PipeKey(self.next);
        self.next = self.next.wrapping_add(1);
        self.open.insert(key, flow);
        key
    }

    /// `end` の端に済んでいない仕事があるか。
    ///
    /// # 契約
    /// - 後: 開いているパイプの [`Flow::busy`] @test(sake::guests pipe::the_default_host_matches_windows)
    pub(in crate::win) fn busy(&self, end: PipeEnd) -> bool {
        self.open.get(&end.key).is_some_and(|flow| flow.busy(end.side))
    }

    /// 終わったスレッドの仕事と答えを捨てる。
    ///
    /// # 契約
    /// - 後: `thread` の仕事も答えも残らない @test(sake::guests pipe::the_default_host_matches_windows)
    /// - 変える: self.done, self.open
    pub(in crate::win) fn forget(&mut self, thread: ThreadId) {
        self.done.remove(&thread);
        for flow in self.open.values_mut() {
            flow.forget(thread);
        }
    }
}

/// パイプ `key` の仕事を進め、済んだものの答えを覚えて待っているスレッドを起こす。`me` は今呼んでいる (待っていない) スレッド。
///
/// # 契約
/// - 拒む: 待っているスレッドを起こせなければ `End`
/// - 後: 進められる仕事を全て済ませ、`me` の他のスレッドを済んだ順に起こす @test(sake::guests pipe::the_default_host_matches_windows)
/// - 変える: dll, env
/// - 失敗: 変えうる dll, env — 答えを覚えた後で起こす途中で止まる
fn advance(dll: &mut Kernel32, core: &Core, env: &mut Env<'_>, key: PipeKey, me: Option<ThreadId>) -> Result<(), End> {
    let Some(flow) = dll.pipes.open.get_mut(&key) else { return Ok(()) };
    for (thread, done) in flow.settle() {
        dll.pipes.done.insert(thread, done);
        if Some(thread) != me {
            dll.parking.wake(env, core.process, thread)?;
        }
    }
    Ok(())
}

/// パイプの端に仕事を並べ、すぐ済めば答え、済まなければ待たせる。
///
/// # 契約
/// - 拒む: 待ちを始められなければ `End`
/// - 後: 済めば [`answer`] の返事、済まなければ [`Pending::Pipe`] で待たせる @test(sake::guests pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 仕事を並べた後で止まる
fn start(ctx: &mut Ctx<'_, '_, Kernel32>, end: PipeEnd, work: Work, outs: Outs) -> Result<Reply, End> {
    let thread = ctx.thread();
    let (dll, core, env) = ctx.parts();
    dll.pipes.open.get_mut(&end.key).ok_or(state("ハンドルの指すパイプが無い"))?.queue(thread, work);
    advance(dll, core, env, end.key, Some(thread))?;
    if let Some(done) = dll.pipes.done.remove(&thread) {
        return answer(ctx, done, outs);
    }
    let signal = signal_of(ctx, thread)?;
    match or_limit(ctx.env().kernel.wait(thread, &[signal], WaitMode::Any, Deadline::Never, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Pipe { outs })),
        Ok(WaitStart::Done(_)) => Err(state("パイプを待つ合図が待つ前に届いている")),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// パイプの待ちが解けた。
///
/// # 契約
/// - 拒む: 合図の他で解けたか、答えが無ければ内部の不変条件の違反
/// - 後: 覚えてある答えの [`answer`] の返事 @test(sake::guests pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`answer`] に従う
pub(in crate::win) fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, outs: Outs, outcome: WaitOutcome) -> Result<Reply, End> {
    if !matches!(outcome, WaitOutcome::Signaled { .. }) {
        return Err(state("パイプの待ちが合図の他で解けた"));
    }
    let thread = ctx.thread();
    let done = ctx.dll_mut().pipes.done.remove(&thread).ok_or(state("起こしたスレッドのパイプの答えが無い"))?;
    answer(ctx, done, outs)
}

/// 済んだ仕事の答えをゲストへ書く。
///
/// # 契約
/// - 拒む: 仕事と書く所の種類が合わなければ内部の不変条件の違反
/// - 後: 読んだか見たバイト・数を書いて TRUE (最後のエラーは変えない)。失敗はそのエラーで FALSE。バッファに書けなければその誤り、数を書けなければ access violation @test(sake::guests pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで書いて止まる
fn answer(ctx: &mut Ctx<'_, '_, Kernel32>, done: Done, outs: Outs) -> Result<Reply, End> {
    let (bytes, buffer, numbers) = match (done, outs) {
        (Done::Failed(error), Outs::Read { .. } | Outs::Write { .. } | Outs::Peek(_)) => return ctx.fail(error, FALSE),
        (Done::Read(bytes), Outs::Read { buffer, count }) => {
            let len = bytes.len();
            (bytes, buffer, [(count.get(), len), (0, 0), (0, 0)])
        }
        (Done::Wrote(len), Outs::Write { count }) => (Vec::new(), Va::new(0), [(count.get(), len), (0, 0), (0, 0)]),
        (Done::Peeked(bytes, held), Outs::Peek([buffer, count, available, left])) => {
            let len = bytes.len();
            (bytes, Va::new(buffer), [(count, len), (available, held), (left, 0)])
        }
        (Done::Read(_) | Done::Wrote(_) | Done::Peeked(..), Outs::Read { .. } | Outs::Write { .. } | Outs::Peek(_)) => return Err(state("パイプの答えと書く所の種類")),
    };
    if !bytes.is_empty()
        && let Err(fault) = abi::write_bytes(ctx.process(), ctx.env(), buffer, &bytes).or_fault()?
    {
        return ctx.fail(WinError::of_buffer(fault), FALSE);
    }
    for (at, number) in numbers {
        let number = u32::try_from(number).map_err(|_| state("32 ビットに収まらないパイプの量"))?;
        if at != 0
            && let Err(reply) = ctx.write_or_raise(Va::new(at), &number.to_le_bytes())?
        {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(TRUE))
}

/// `CreatePipe(hReadPipe, hWritePipe, lpPipeAttributes, nSize)`。
///
/// # 契約
/// - 拒む: `security::attributes` が拒む SECURITY_ATTRIBUTES、ハンドルが尽きれば `End`
/// - 後: 空のパイプの読む端と書く端のハンドルを書いて TRUE (最後のエラーは変えない)。置ける量は大きさ (0 なら 4096)。書けなければ access violation @test(sake::guests pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 端を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_pipe(ctx: &mut Ctx<'_, '_, Kernel32>, (read_at, write_at, attributes, size): (u32, u32, u32, u32)) -> Result<Reply, End> {
    if attributes != 0 {
        crate::win::security::attributes(ctx.process(), ctx.env(), "CreatePipe", attributes)?;
    }
    let room = if size == 0 { DEFAULT_ROOM } else { size };
    let key = ctx.dll_mut().pipes.insert(Flow::new(host_len(room)));
    for (at, side) in [(read_at, Side::Read), (write_at, Side::Write)] {
        let handle = ctx.parts().1.handles.insert(Object::Pipe(PipeEnd { key, side })).ok_or(End::Limit(kome::Resource::HostMemory))?;
        if let Err(reply) = ctx.write_or_raise(Va::new(at), &handle.0.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(TRUE))
}

/// `PeekNamedPipe(hNamedPipe, lpBuffer, nBufferSize, lpBytesRead, lpTotalBytesAvail, lpBytesLeftThisMessage)`。
///
/// # 契約
/// - 拒む: コンソールとレジストリのキーのハンドルは止める。[`start`] の拒むもの
/// - 後: 読む端なら、取り出さずに見たバイトと数を書いて TRUE。書く端は ERROR_ACCESS_DENIED、パイプでないハンドルは ERROR_INVALID_FUNCTION、無いハンドルは ERROR_INVALID_HANDLE、空で書く端が閉じていれば ERROR_BROKEN_PIPE で FALSE。同じハンドルの読み出しが待っていれば、それが済むまで待つ @test(sake::guests pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`start`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn peek_named_pipe(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, buffer, len, count, available, left): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "PeekNamedPipe";
    let end = match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Pipe(end)) => end,
        Some(Object::ConsoleInput | Object::ConsoleOutput(_)) => return Err(unsupported(API, Kernel32Case::ConsoleHandle)),
        Some(Object::Key(_)) => return Err(unsupported(API, Kernel32Case::RegistryKeyHandle)),
        Some(Object::File(_)) => return ctx.fail(WinError::INVALID_FUNCTION, FALSE),
        Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_)) | None => {
            return ctx.fail(WinError::INVALID_HANDLE, FALSE);
        }
    };
    if end.side == Side::Write {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    start(ctx, end, Work::Peek(host_len(len)), Outs::Peek([buffer, count, available, left]))
}

/// パイプの端 `end` の ReadFile (`reading`) か WriteFile。転送量は呼び出し元が 0 にしてある。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 違う端は ERROR_ACCESS_DENIED、触れないバッファはその誤りで FALSE。他は [`start`] の返事 @test(sake::guests pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`start`] に従う
///
/// 篩型で絞らない: 番地と長さはゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, PipeEnd, bool, Va, u32, Va) -> Result<Reply, End>)]
pub(super) fn transfer(ctx: &mut Ctx<'_, '_, Kernel32>, end: PipeEnd, reading: bool, buffer: Va, len: u32, count: Va) -> Result<Reply, End> {
    match (end.side, reading) {
        (Side::Read, true) => {
            if let Err(fault) = abi::probe(ctx.process(), ctx.env(), buffer, host_len(len), Access::Write).or_fault()? {
                return ctx.fail(WinError::of_buffer(fault), FALSE);
            }
            start(ctx, end, Work::Read(host_len(len)), Outs::Read { buffer, count })
        }
        (Side::Write, false) => {
            let mut bytes = vec![0; host_len(len)];
            if let Err(fault) = abi::read_into(ctx.process(), ctx.env(), buffer, &mut bytes).or_fault()? {
                return ctx.fail(WinError::of_written(fault), FALSE);
            }
            start(ctx, end, Work::Write(bytes), Outs::Write { count })
        }
        (Side::Read, false) | (Side::Write, true) => ctx.fail(WinError::ACCESS_DENIED, FALSE),
    }
}

/// パイプの端のハンドルを閉じる。
///
/// # 契約
/// - 拒む: 待っているスレッドを起こせなければ `End`
/// - 後: 端の数を減らし、相手の端で待つ仕事を済ませ、両方の端が無くなればパイプを忘れる @test(sake::guests pipe::the_default_host_matches_windows)
/// - 変える: dll, env
/// - 失敗: 変えうる dll, env — 端を閉じた後で起こす途中で止まる
pub(in crate::win) fn close(dll: &mut Kernel32, core: &Core, env: &mut Env<'_>, end: PipeEnd) -> Result<(), End> {
    let gone = dll.pipes.open.get_mut(&end.key).ok_or(state("閉じるハンドルの指すパイプが無い"))?.close(end.side);
    advance(dll, core, env, end.key, None)?;
    if gone {
        dll.pipes.open.remove(&end.key);
    }
    Ok(())
}
