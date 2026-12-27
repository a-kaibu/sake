//! パイプ (kernel32 の CreatePipe・CreateNamedPipe の端と、その ReadFile・WriteFile・FlushFileBuffers・CloseHandle)。
//!
//! 中身と待ちの規則は [`link`] にある。仕事を済ませた答えは待っているスレッドの分として覚え、スレッドが起きてから自分の
//! バッファへ書く。書いたバイトは済んだときに渡っているので、起きるまでの間に他のスレッドが読んでも混ざらない
//! (Windows 実機 guest/pipe.golden と guest/nuldevice.golden)。
//!
//! パイプの表はシステム全体に一つで、別のプロセスの端ともつながる ([`crate::win::Windows::exchange`])。名前の読み方は [`names`]、作って
//! 開くのは [`named`]、端への問い合わせと頼みは [`control`] にある。

pub mod control;
pub mod later;
pub mod named;
pub mod names;
pub mod waits;

use sake_kernel32_core::pipe::info::{message_left, room};
use kome::{WaitOutcome, Deadline, Interruptible, WaitMode, WaitStart};
use sake::win::portable::{HandleOut, SecurityIn};
use sake::end::{End, or_limit};
use sake::guest::{Va, host_len};
use sake::win::{Reply, abi, state, Pending};
use sake::win::abi::Guest;
use sake::win::api::{FALSE, Api, TRUE, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::{Side as Touch, WinError};
use sake::win::kernel32::pipe::later::Apply as _;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::kernel32::notice::Notice;
use sake::win::kernel32::overlapped::Status;
use sake_kernel32_core::pipe::link::{Done, Built, Link, Mode, Stage, Work};
use sake::win::kernel32::pipe::{Outs, short, Asker, Asking, EndKey, NO_DATA, advance};
use sake_kernel32_core::pipe::rights::Rights;
use sake::win::args::DataLength;
use sake_cpu::exec::Access;
use sake::win::cases::Kernel32Case;
use sake::win::handles::{Handle, Object};
use crate::notice::Area;
use crate::park::signal_of;
use sake::win::kernel32::pipe::later::{After, Later};

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "CreatePipe", portable create_pipe),
    api!(Kernel32, "PeekNamedPipe", portable peek_named_pipe),
];

/// パイプの端に呼び出しを頼み、すぐ済めば答え、済まなければ待たせる。非同期の端の OVERLAPPED の要求は待たせない。
///
/// # 契約
/// - 拒む: 待ちを始められなければ `End`
/// - 後: 済めば [`answer`] か [`later::at_once`] の返事。済まなければ、非同期の要求は覚えて ERROR_IO_PENDING、他は [`Pending::Pipe`] で待たせる @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests npasync::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 呼び出しを頼んだ後で止まる
fn start(ctx: &mut Ctx<'_, '_, Kernel32>, end: EndKey, work: Work, outs: Outs, notice: Option<Notice>) -> Result<Reply, End> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let width = needs::word(ctx);
    let lamp = ctx.dll().pipes.lamp(end);
    let request = lamp.filter(|lamp| lamp.overlapped).zip(notice);
    let after = lamp.filter(|_| request.is_none()).map(|lamp| After::of(lamp, &work));
    if request.is_some() {
        crate::pipe::later::issued(ctx, end)?;
    }
    let (dll, _, env) = ctx.parts();
    let (key, ticket) = match dll.pipes.ask(end, Asker { thread, process, signal: None, after, later: None }, work) {
        Asking::Asked(key, ticket) => (key, ticket),
        Asking::Cut(done) => {
            if let Some(after) = after {
                after.apply(env, &done)?;
            }
            return answer(ctx, done, outs, None);
        }
    };
    advance(dll, env, key, (process, Some(thread)))?;
    let request = request.map(|(lamp, notice)| {
        let (buffer, count) = match outs {
            Outs::Read { buffer, count } => (buffer, count),
            Outs::Write { count } => (Va::new(0), count),
            Outs::Nothing | Outs::Peek(_) | Outs::Asked { .. } => (Va::new(0), Va::new(0)),
        };
        let (bound, quiet) = dll.pipes.noticed(end);
        (Later { end, link: key, notice, buffer, lamp, width, port: bound.filter(|_| !notice.silent), quiet }, count)
    });
    if let Some(done) = dll.pipes.done.remove(&thread) {
        // すぐに断られた呼び出しは OVERLAPPED に結果を書かない。
        if matches!(done, Done::Refused(_)) {
            return answer(ctx, done, outs, None);
        }
        return match request {
            Some((request, count)) => crate::pipe::later::at_once(ctx, &request, count, done),
            None => answer(ctx, done, outs, notice),
        };
    }
    if let Some(notice) = notice {
        crate::notice::kept(ctx, notice)?;
    }
    if let Some((request, _)) = request {
        ctx.dll_mut().pipes.askers.get_mut(&ticket).ok_or(state("非同期の要求の頼み手が無い"))?.later = Some(request);
        return ctx.fail(WinError::IO_PENDING, FALSE);
    }
    let signal = signal_of(ctx, thread)?;
    ctx.dll_mut().pipes.askers.get_mut(&ticket).ok_or(state("待つ呼び出しの頼み手が無い"))?.signal = Some(signal);
    match or_limit(ctx.env().kernel.wait(thread, &[signal], WaitMode::Any, Deadline::Never, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Pipe { outs, notice })),
        Ok(WaitStart::Done(_)) => Err(state("パイプを待つ合図が待つ前に届いている")),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// ハンドル `handle` の指すパイプの端。
///
/// # 契約
/// - 拒む: コンソール・レジストリのキー・ソケットのハンドルは `api` の `Unsupported`
/// - 後: パイプの端。ファイルと NUL は `other`、他のハンドルと無いハンドルは ERROR_INVALID_HANDLE @test(sake::guests npmessage::the_default_host_matches_windows)
fn end_of(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, other: WinError) -> Result<Result<EndKey, WinError>, End> {
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Pipe(end)) => Ok(Ok(end)),
        Some(Object::ConsoleOutput(_)) => Err(unsupported(api, Kernel32Case::ConsoleHandle)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(unsupported(api, Kernel32Case::RegistryKeyHandle)),
        Some(Object::Socket(_)) => Err(unsupported(api, Kernel32Case::SocketHandle)),
        Some(Object::File(_) | Object::Directory(_) | Object::Null) => Ok(Err(other)),
        Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_)) | None => Ok(Err(WinError::INVALID_HANDLE)),
    }
}

/// パイプの端 `end` を指す、継承の印が `inherit` の新しいハンドル。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `End`
/// - 後: `end` を指し、継承の印が `inherit` のハンドル @test(sake::guests childpipe::the_default_host_matches_windows)
/// - 失敗: 無変更
fn end_handle(ctx: &mut Ctx<'_, '_, Kernel32>, end: EndKey, inherit: bool) -> Result<Handle, End> {
    let handle = ctx.parts().1.handles.insert(Object::Pipe(end)).ok_or(End::Limit(kome::Resource::HostMemory))?;
    ctx.parts().1.handles.set_inherited(handle, inherit);
    Ok(handle)
}

/// `CreatePipe(hReadPipe, hWritePipe, lpPipeAttributes, nSize)`。
///
/// # 契約
/// - 拒む: `security::attributes` が拒む SECURITY_ATTRIBUTES、ハンドルが尽きれば `End`
/// - 後: 空のパイプの読む端と書く端のハンドルを書いて TRUE (最後のエラーは変えない)。置ける量は大きさ (0 なら 4096)。書けなければ access violation @test(sake::guests pipe::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 端を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (HandleOut, HandleOut, SecurityIn, DataLength)) -> Result<Reply, End>)]
fn create_pipe(ctx: &mut Ctx<'_, '_, Kernel32>, (read_at, write_at, attributes, size): (HandleOut, HandleOut, SecurityIn, DataLength)) -> Result<Reply, End> {
    let inherit = !attributes.is_null() && sake::win::security::attributes(ctx.process(), ctx.env(), "CreatePipe", attributes)?;
    let size = room(size.0);
    let pipes = &mut ctx.dll_mut().pipes;
    let family = pipes.nameless();
    // 書く端は、作った時からつながっているクライアントの端になる。
    let read = pipes.serve(Link::new(Built { message: false, rooms: [host_len(size), 0], mode: Mode::default(), serial: true }), family, None, [size; 2], (Rights::READ_END, None));
    let write = pipes.joined(read).map(|(key, ..)| key).and_then(|key| pipes.join(key, Rights::WRITE_END, None)).ok_or(state("作ったパイプが無い"))?;
    let own = ctx.core().pid;
    for end in [read, write] {
        ctx.dll_mut().pipes.claimed(end, own);
    }
    for (at, end) in [(read_at, read), (write_at, write)] {
        let handle = end_handle(ctx, end, inherit)?;
        if let Err(reply) = ctx.write_or_raise(at.at(), &at.encoded(handle.0))? {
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
/// - 失敗: 変えうる ctx — [`start`] に従う
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Va, Va, Va)) -> Result<Reply, End>)]
fn peek_named_pipe(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, buffer, len, count, available, left): (Handle, Va, DataLength, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "PeekNamedPipe";
    let end = match end_of(ctx, API, handle.0, WinError::INVALID_FUNCTION)? {
        Ok(end) => end,
        Err(error) => return ctx.fail(error, FALSE),
    };
    if !ctx.dll().pipes.rights(end)?.has(Rights::READ) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    start(ctx, end, Work::Peek(host_len(len.0)), Outs::Peek([buffer.get(), count.get(), available.get(), left.get()]), None)
}

/// パイプの端 `end` の ReadFile (`reading`) か WriteFile。転送量は呼び出し元が 0 に、`area` の Internal は STATUS_PENDING にしてある。
///
/// # 契約
/// - 拒む: [`start`] と [`notice::placed`] の拒むもの
/// - 後: 違う端は ERROR_ACCESS_DENIED、イベントでないハンドルは ERROR_INVALID_HANDLE、OVERLAPPED の扱えない位置は ERROR_INVALID_PARAMETER、読む端の無い書き込みは ERROR_NO_DATA、触れないバッファはその誤りで FALSE。他は [`start`] の返事 (位置は見ない) @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests overlapedge::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`start`] に従う
/// - 順序: 端 → 読む先のバッファ → イベント → 位置 → 読む端の有無 → 書く中身
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, EndKey, bool, (Va, u32), Va, Option<Area>) -> Result<Reply, End>)]
pub(super) fn transfer(ctx: &mut Ctx<'_, '_, Kernel32>, end: EndKey, reading: bool, (buffer, len): (Va, u32), count: Va, area: Option<Area>) -> Result<Reply, End> {
    if !ctx.dll().pipes.rights(end)?.has(if reading { Rights::READ } else { Rights::WRITE }) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    if reading && let Err(fault) = abi::probe(ctx.process(), ctx.env(), buffer, host_len(len), Access::Write).or_fault()? {
        return ctx.fail(WinError::of_buffer(fault, Touch::Out), FALSE);
    }
    let notice = match crate::notice::placed(ctx, area, reading)? {
        Ok(notice) => notice,
        Err(error) => return ctx.fail(error, FALSE),
    };
    if reading {
        return start(ctx, end, Work::Read(host_len(len)), Outs::Read { buffer, count }, notice);
    }
    if ctx.dll().pipes.joined(end).is_some_and(|(_, _, pipe)| pipe.link.stage() == Stage::Closing) {
        return ctx.fail(NO_DATA, FALSE);
    }
    // 非同期の端の合図は、書く中身を読めなくても下りる (guest/npasync.golden の buffer.write)。
    if notice.is_some() {
        crate::pipe::later::issued(ctx, end)?;
    }
    let bytes = match abi::read_vec(ctx.process(), ctx.env(), buffer, host_len(len)).or_fault()? {
        Ok(bytes) => bytes,
        Err(fault) => return ctx.fail(WinError::of_buffer(fault, Touch::Caught), FALSE),
    };
    start(ctx, end, Work::Write(bytes), Outs::Write { count }, notice)
}

/// パイプの端 `end` の FlushFileBuffers。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 書く端なら、書いたものが全て読まれるまで待って TRUE (待つ間に読む端が閉じれば ERROR_BROKEN_PIPE で FALSE)。読む端は ERROR_ACCESS_DENIED で FALSE @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests nuldevice::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`start`] に従う
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, EndKey) -> Result<Reply, End>)]
pub(super) fn flush(ctx: &mut Ctx<'_, '_, Kernel32>, end: EndKey) -> Result<Reply, End> {
    if !ctx.dll().pipes.rights(end)?.has(Rights::WRITE) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    start(ctx, end, Work::Flush, Outs::Nothing, None)
}

/// パイプの待ちが解けた。
///
/// # 契約
/// - 拒む: 合図の他で解けたか、答えが無ければ内部の不変条件の違反
/// - 後: 覚えてある答えの [`answer`] の返事 @test(sake::guests pipe::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`answer`] に従う
pub(crate) fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, outs: Outs, notice: Option<Notice>, outcome: WaitOutcome) -> Result<Reply, End> {
    if !matches!(outcome, WaitOutcome::Signaled { .. }) {
        return Err(state("パイプの待ちが合図の他で解けた"));
    }
    let thread = ctx.thread();
    let done = ctx.dll_mut().pipes.done.remove(&thread).ok_or(state("起こしたスレッドのパイプの答えが無い"))?;
    let reply = answer(ctx, done, outs, notice)?;
    if let Some(notice) = notice {
        crate::notice::left(ctx, notice)?;
    }
    Ok(reply)
}

/// 済んだ呼び出しの答えをゲストへ書く。
///
/// # 契約
/// - 拒む: 呼び出しと書く所の種類が合わなければ内部の不変条件の違反
/// - 後: 読んだか見たバイト・数を書いて TRUE (最後のエラーは変えない)。メッセージの読み残しは書いた後で ERROR_MORE_DATA、失敗は何も書かずにそのエラーで FALSE。バッファに書けなければその誤り、数を書けなければ access violation @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests npmessage::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで書いて止まる
pub fn answer(ctx: &mut Ctx<'_, '_, Kernel32>, done: Done, outs: Outs, notice: Option<Notice>) -> Result<Reply, End> {
    let mut status = Status::Success;
    let (bytes, buffer, numbers) = match (done, outs) {
        (Done::Refused(refused) | Done::Failed(refused), Outs::Read { .. } | Outs::Write { .. } | Outs::Nothing | Outs::Peek(_) | Outs::Asked { .. }) => return crate::notice::finished(ctx, notice, refused, 0),
        (Done::Fine, Outs::Nothing) => return crate::notice::finished(ctx, notice, Status::Success, 0),
        (Done::Read(bytes, more), Outs::Read { buffer, count }) => {
            let len = short(bytes.len())?;
            if more {
                status = Status::MoreData;
            }
            (bytes, buffer, [(count.get(), len), (0, 0), (0, 0), (0, 0)])
        }
        (Done::Wrote(len), Outs::Write { count }) => (Vec::new(), Va::new(0), [(count.get(), short(len)?), (0, 0), (0, 0), (0, 0)]),
        (Done::Peeked { bytes, held, left }, Outs::Peek([buffer, count, available, rest])) => {
            let len = short(bytes.len())?;
            let left = match left {
                Some(left) => short(left)?,
                None => message_left(len),
            };
            (bytes, Va::new(buffer), [(count, len), (available, short(held)?), (rest, left), (0, 0)])
        }
        (Done::Looked(mode), Outs::Asked { end, at }) => (Vec::new(), Va::new(0), ctx.dll().pipes.told(end, mode, at)?),
        (Done::Fine | Done::Read(..) | Done::Wrote(_) | Done::Peeked { .. } | Done::Looked(_), Outs::Read { .. } | Outs::Write { .. } | Outs::Nothing | Outs::Peek(_) | Outs::Asked { .. }) => return Err(state("パイプの答えと書く所の種類")),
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
    match fault {
        Some(fault) => {
            if let Some(notice) = notice
                && let Err(reply) = crate::notice::settled(ctx, notice, status, len)?
            {
                return Ok(reply);
            }
            ctx.fail(WinError::of_buffer(fault, Touch::Out), FALSE)
        }
        None => crate::notice::finished(ctx, notice, status, len),
    }
}
