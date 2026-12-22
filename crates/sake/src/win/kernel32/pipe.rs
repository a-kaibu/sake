//! 名前の無いパイプ (kernel32 の CreatePipe・PeekNamedPipe と、パイプの ReadFile・WriteFile)。
//!
//! 中身と待ちの規則は [`duct`] にある。仕事を済ませた答えは待っているスレッドの分として覚え、スレッドが起きてから自分の
//! バッファへ書く。書いたバイトは済んだときに渡っているので、起きるまでの間に他のスレッドが読んでも混ざらない
//! (Windows 実機 guest/pipe.golden と guest/nuldevice.golden)。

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
use crate::win::kernel32::overlapped::{self, Area, Notice, Status};
use crate::win::kernel32::park::signal_of;
use crate::win::{Core, Pending, Reply, state};

pub mod duct;
use self::duct::{Done, Duct, Side, Work};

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

impl PipeKey {
    /// ファイルの番号 (両方の端とその写しは同じ、別のパイプは違う、0 でない値)。
    ///
    /// # 契約
    /// - 後: 識別より 1 大きい値 @kani(pipe_file_numbers)
    ///
    /// 篩型で絞らない: 識別はどの値でも (1 を足すだけ)
    #[flux_rs::spec(fn(Self) -> u64)]
    pub(super) fn number(self) -> u64 {
        u64::from(self.0).saturating_add(1)
    }
}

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
    open: BTreeMap<PipeKey, Open>,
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
        /// 転送量 (OVERLAPPED があれば無くてよい)。
        count: Option<Va>,
    },
    /// WriteFile: 転送量。
    Write {
        /// 転送量 (OVERLAPPED があれば無くてよい)。
        count: Option<Va>,
    },
    /// FlushFileBuffers。
    Flush,
    /// PeekNamedPipe: バッファ・見たバイト数・読める数・残りの数 (0 は書かない)。
    Peek([u32; 4]),
}

/// 開いているパイプ。
#[derive(Debug)]
struct Open {
    /// 中身と待ち。
    duct: Duct,
    /// 読む端と書く端の位置 (SetFilePointer が動かすだけで、読み書きは見ない)。
    at: [u64; 2],
}

impl Pipes {
    /// パイプ `duct` を登録する。
    ///
    /// # 契約
    /// - 後: 使っていない識別で登録し、その識別を返す @test(sake::guests pipe::the_default_host_matches_windows)
    /// - 変える: self.next, self.open
    pub(in crate::win) fn insert(&mut self, duct: Duct) -> PipeKey {
        let key = PipeKey(self.next);
        self.next = self.next.wrapping_add(1);
        self.open.insert(key, Open { duct, at: [0; 2] });
        key
    }

    /// `end` の端のハンドルを一つ写した。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `None`
    /// - 後: その端のハンドルの数を一つ増やす @test(sake::guests pipedup::the_default_host_matches_windows)
    /// - 変える: self.open
    #[flux_rs::spec(fn(&mut Pipes, PipeEnd) -> Option<()>)]
    pub(super) fn duplicated(&mut self, end: PipeEnd) -> Option<()> {
        self.open.get_mut(&end.key)?.duct.duplicated(end.side);
        Some(())
    }

    /// `end` の端に済んでいない仕事があるか。
    ///
    /// # 契約
    /// - 後: 開いているパイプの [`Duct::busy`] @test(sake::guests pipe::the_default_host_matches_windows)
    pub(in crate::win) fn busy(&self, end: PipeEnd) -> bool {
        self.open.get(&end.key).is_some_and(|open| open.duct.busy(end.side))
    }

    /// `end` の端の位置と、長さに見える数。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `None` (メモリにある量は 64 ビットに収まる)
    /// - 後: 端の位置。長さは、読む端なら読まれていないバイトの数、書く端なら 0 @test(sake::guests nuldevice::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はゲストが決める
    #[flux_rs::spec(fn(&Pipes, PipeEnd) -> Option<(u64, u64)>)]
    pub(super) fn extent(&self, end: PipeEnd) -> Option<(u64, u64)> {
        let open = self.open.get(&end.key)?;
        let [read, write] = open.at;
        Some(match end.side {
            Side::Read => (read, u64::try_from(open.duct.held()).ok()?),
            Side::Write => (write, 0),
        })
    }

    /// `end` の端の位置を `position` にする。
    ///
    /// # 契約
    /// - 後: 開いていれば、その端の位置だけが変わる @test(sake::guests nuldevice::the_default_host_matches_windows)
    /// - 変える: self.open
    ///
    /// 篩型で絞らない: 位置はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Pipes, PipeEnd, u64))]
    pub(super) fn seek(&mut self, end: PipeEnd, position: u64) {
        if let Some(open) = self.open.get_mut(&end.key) {
            let [read, write] = open.at;
            open.at = match end.side {
                Side::Read => [position, write],
                Side::Write => [read, position],
            };
        }
    }

    /// 終わったスレッドの仕事と答えを捨てる。
    ///
    /// # 契約
    /// - 後: `thread` の仕事も答えも残らない @test(sake::guests pipe::the_default_host_matches_windows)
    /// - 変える: self.done, self.open
    pub(in crate::win) fn forget(&mut self, thread: ThreadId) {
        self.done.remove(&thread);
        for open in self.open.values_mut() {
            open.duct.forget(thread);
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
    let Some(open) = dll.pipes.open.get_mut(&key) else { return Ok(()) };
    for (thread, done) in open.duct.settle() {
        dll.pipes.done.insert(thread, done);
        if Some(thread) != me {
            dll.parking.wake(env, core.process, thread)?;
        }
    }
    Ok(())
}

/// スレッド `thread` が終わった。`alive` はプロセスが生きているか。
///
/// # 契約
/// - 拒む: 待っているスレッドを起こせなければ `End`
/// - 後: `thread` の仕事も答えも残らず、プロセスが生きていれば、その仕事の後ろに並んでいた仕事を進める @test(sake::guests pipe::the_default_host_matches_windows)
/// - 変える: dll, env
/// - 失敗: 変えうる dll, env — 仕事を捨てた後で起こす途中で止まる
pub(in crate::win) fn thread_exited(dll: &mut Kernel32, core: &Core, env: &mut Env<'_>, thread: ThreadId, alive: bool) -> Result<(), End> {
    dll.pipes.forget(thread);
    if alive {
        let keys: Vec<PipeKey> = dll.pipes.open.keys().copied().collect();
        for key in keys {
            advance(dll, core, env, key, None)?;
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
fn start(ctx: &mut Ctx<'_, '_, Kernel32>, end: PipeEnd, work: Work, outs: Outs, notice: Option<Notice>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let (dll, core, env) = ctx.parts();
    dll.pipes.open.get_mut(&end.key).ok_or(state("ハンドルの指すパイプが無い"))?.duct.queue(thread, work);
    advance(dll, core, env, end.key, Some(thread))?;
    if let Some(done) = dll.pipes.done.remove(&thread) {
        // すぐに断られた読み書きは OVERLAPPED に結果を書かない。
        let notice = notice.filter(|_| !matches!(done, Done::Failed(_)));
        return answer(ctx, done, outs, notice);
    }
    if let Some(notice) = notice {
        overlapped::kept(ctx, notice)?;
    }
    let signal = signal_of(ctx, thread)?;
    match or_limit(ctx.env().kernel.wait(thread, &[signal], WaitMode::Any, Deadline::Never, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Pipe { outs, notice })),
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
pub(in crate::win) fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, outs: Outs, notice: Option<Notice>, outcome: WaitOutcome) -> Result<Reply, End> {
    if !matches!(outcome, WaitOutcome::Signaled { .. }) {
        return Err(state("パイプの待ちが合図の他で解けた"));
    }
    let thread = ctx.thread();
    let done = ctx.dll_mut().pipes.done.remove(&thread).ok_or(state("起こしたスレッドのパイプの答えが無い"))?;
    let reply = answer(ctx, done, outs, notice)?;
    if let Some(notice) = notice {
        overlapped::left(ctx, notice)?;
    }
    Ok(reply)
}

/// 済んだ仕事の答えをゲストへ書く。
///
/// # 契約
/// - 拒む: 仕事と書く所の種類が合わなければ内部の不変条件の違反
/// - 後: 読んだか見たバイト・数を書いて TRUE (最後のエラーは変えない)。失敗はそのエラーで FALSE。バッファに書けなければその誤り、数を書けなければ access violation @test(sake::guests pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで書いて止まる
fn answer(ctx: &mut Ctx<'_, '_, Kernel32>, done: Done, outs: Outs, notice: Option<Notice>) -> Result<Reply, End> {
    let (bytes, buffer, numbers) = match (done, outs) {
        (Done::Failed(error), Outs::Read { .. } | Outs::Write { .. } | Outs::Peek(_) | Outs::Flush) => {
            if let Some(notice) = notice
                && let Err(reply) = overlapped::settled(ctx, notice, Status::PipeBroken, 0)?
            {
                return Ok(reply);
            }
            return ctx.fail(error, FALSE);
        }
        (Done::Flushed, Outs::Flush) => return Ok(Reply::Return(TRUE)),
        (Done::Read(bytes), Outs::Read { buffer, count }) => {
            let len = short(bytes.len())?;
            (bytes, buffer, [(count.map_or(0, Va::get), len), (0, 0), (0, 0)])
        }
        (Done::Wrote(len), Outs::Write { count }) => {
            let len = short(len)?;
            (Vec::new(), Va::new(0), [(count.map_or(0, Va::get), len), (0, 0), (0, 0)])
        }
        (Done::Peeked(bytes, held), Outs::Peek([buffer, count, available, left])) => {
            let len = short(bytes.len())?;
            (bytes, Va::new(buffer), [(count, len), (available, short(held)?), (left, message_left(len))])
        }
        (Done::Read(_) | Done::Wrote(_) | Done::Flushed | Done::Peeked(..), Outs::Read { .. } | Outs::Write { .. } | Outs::Peek(_) | Outs::Flush) => return Err(state("パイプの答えと書く所の種類")),
    };
    // 数は、バッファに書けなくても書く (guest/pipe.golden の peek.badbuffer)。バッファの無い覗き見は、数だけを書く。
    let fault = if bytes.is_empty() || buffer == Va::new(0) { None } else { abi::write_bytes(ctx.process(), ctx.env(), buffer, &bytes).or_fault()?.err() };
    for (at, number) in numbers {
        if at != 0
            && let Err(reply) = ctx.write_or_raise(Va::new(at), &number.to_le_bytes())?
        {
            return Ok(reply);
        }
    }
    let [(_, len), ..] = numbers;
    if let Some(notice) = notice
        && let Err(reply) = overlapped::settled(ctx, notice, Status::Success, len)?
    {
        return Ok(reply);
    }
    match fault {
        Some(fault) => ctx.fail(WinError::of_buffer(fault), FALSE),
        None => Ok(Reply::Return(TRUE)),
    }
}

/// パイプの量を、ゲストに見せる 32 ビットの数にする。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ内部の不変条件の違反
/// - 後: 同じ数 @test(sake::guests pipe::the_default_host_matches_windows)
///
/// 篩型で絞らない: 量はどの値でも (収まりを確かめるだけ)
#[flux_rs::spec(fn(usize) -> Result<u32, End>)]
fn short(len: usize) -> Result<u32, End> {
    u32::try_from(len).map_err(|_| state("32 ビットに収まらないパイプの量"))
}

/// 覗き見が返す「メッセージの残り」。メッセージの区切りの無いパイプでは、0 から見たバイト数を引いた値になる。
///
/// # 契約
/// - 後: `seen` を足すと 0 に戻る値 @kani(pipe_numbers) @test(sake::guests pipe::the_default_host_matches_windows)
///
/// 篩型で絞らない: 32 ビットの剰余の引き算は Flux の篩型に無い
#[flux_rs::spec(fn(u32) -> u32)]
const fn message_left(seen: u32) -> u32 {
    seen.wrapping_neg()
}

/// 大きさ `size` で作ったパイプに置けるバイトの数。
///
/// # 契約
/// - 後: 0 なら [`DEFAULT_ROOM`]、他は `size` @kani(pipe_numbers) @test(sake::guests pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(size: u32) -> u32[if size == 0 { 4096 } else { size }])]
const fn room(size: u32) -> u32 {
    if size == 0 { DEFAULT_ROOM } else { size }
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
    let key = ctx.dll_mut().pipes.insert(Duct::new(host_len(room(size))));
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
        Some(Object::ConsoleOutput(_)) => return Err(unsupported(API, Kernel32Case::ConsoleHandle)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => return Err(unsupported(API, Kernel32Case::RegistryKeyHandle)),
        Some(Object::Socket(_)) => return Err(unsupported(API, Kernel32Case::SocketHandle)),
        Some(Object::File(_) | Object::Null) => return ctx.fail(WinError::INVALID_FUNCTION, FALSE),
        Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_)) | None => {
            return ctx.fail(WinError::INVALID_HANDLE, FALSE);
        }
    };
    if end.side == Side::Write {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    start(ctx, end, Work::Peek(host_len(len)), Outs::Peek([buffer, count, available, left]), None)
}

/// パイプの端 `end` の ReadFile (`reading`) か WriteFile。転送量は呼び出し元が 0 に、`area` の Internal は STATUS_PENDING にしてある。
///
/// # 契約
/// - 拒む: [`start`] と [`overlapped::opened`] の拒むもの
/// - 後: 違う端は ERROR_ACCESS_DENIED、イベントでないハンドルは ERROR_INVALID_HANDLE、OVERLAPPED の扱えない位置は ERROR_INVALID_PARAMETER、読む端の無い書き込みは ERROR_NO_DATA、触れないバッファはその誤りで FALSE。他は [`start`] の返事 (位置は見ない) @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests overlapedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`start`] に従う
/// - 順序: 端 → 読む先のバッファ → イベント → 位置 → 読む端の有無 → 書く中身
///
/// 篩型で絞らない: 番地と長さはゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, PipeEnd, bool, (Va, u32), Option<Va>, Option<Area>) -> Result<Reply, End>)]
pub(super) fn transfer(ctx: &mut Ctx<'_, '_, Kernel32>, end: PipeEnd, reading: bool, (buffer, len): (Va, u32), count: Option<Va>, area: Option<Area>) -> Result<Reply, End> {
    if reading != (end.side == Side::Read) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    if reading && let Err(fault) = abi::probe(ctx.process(), ctx.env(), buffer, host_len(len), Access::Write).or_fault()? {
        return ctx.fail(WinError::of_buffer(fault), FALSE);
    }
    let notice = match overlapped::placed(ctx, if reading { "ReadFile" } else { "WriteFile" }, area, reading)? {
        Ok(placed) => placed.map(|(notice, _)| notice),
        Err(error) => return ctx.fail(error, FALSE),
    };
    if reading {
        return start(ctx, end, Work::Read(host_len(len)), Outs::Read { buffer, count }, notice);
    }
    if ctx.dll().pipes.open.get(&end.key).is_some_and(|open| open.duct.abandoned()) {
        return ctx.fail(duct::NO_DATA, FALSE);
    }
    let mut bytes = vec![0; host_len(len)];
    if let Err(fault) = abi::read_into(ctx.process(), ctx.env(), buffer, &mut bytes).or_fault()? {
        return ctx.fail(WinError::of_buffer(fault), FALSE);
    }
    start(ctx, end, Work::Write(bytes), Outs::Write { count }, notice)
}

/// パイプの端 `end` の FlushFileBuffers。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 書く端なら、書いたものが全て読まれるまで待って TRUE (待つ間に読む端が閉じれば ERROR_BROKEN_PIPE で FALSE)。読む端は ERROR_ACCESS_DENIED で FALSE @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests nuldevice::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`start`] に従う
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, PipeEnd) -> Result<Reply, End>)]
pub(super) fn flush(ctx: &mut Ctx<'_, '_, Kernel32>, end: PipeEnd) -> Result<Reply, End> {
    match end.side {
        Side::Read => ctx.fail(WinError::ACCESS_DENIED, FALSE),
        Side::Write => start(ctx, end, Work::Flush, Outs::Flush, None),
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
    let gone = dll.pipes.open.get_mut(&end.key).ok_or(state("閉じるハンドルの指すパイプが無い"))?.duct.close(end.side);
    advance(dll, core, env, end.key, None)?;
    if gone {
        dll.pipes.open.remove(&end.key);
    }
    Ok(())
}

#[cfg(kani)]
mod proofs;
