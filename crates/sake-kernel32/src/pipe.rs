//! パイプ (kernel32 の CreatePipe・CreateNamedPipe の端と、その ReadFile・WriteFile・FlushFileBuffers・CloseHandle)。
//!
//! 中身と待ちの規則は [`link`] にある。仕事を済ませた答えは待っているスレッドの分として覚え、スレッドが起きてから自分の
//! バッファへ書く。書いたバイトは済んだときに渡っているので、起きるまでの間に他のスレッドが読んでも混ざらない
//! (Windows 実機 guest/pipe.golden と guest/nuldevice.golden)。
//!
//! パイプの表はシステム全体に一つで、別のプロセスの端ともつながる ([`crate::win::Windows::exchange`])。名前の読み方は [`names`]、作って
//! 開くのは [`named`]、端への問い合わせと頼みの表は [`ops`] にある。

pub mod ops;
pub mod later;
pub mod named;
pub mod names;
pub mod waits;

use kome::{Interruptible, WaitOutcome, WaitStart};
use sake::end::{End, or_limit};
use sake::guest::host_len;
use sake::host::FoldedPath;
use sake::win::api::{Api, TRUE, Widths, api};
use sake::win::args::DataLength;
use sake::win::ctx::Ctx;
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::notice::Notice;
use sake::win::kernel32::pipe::calls::calls;
use sake::win::kernel32::pipe::{EndKey, Outs};
use sake::win::portable::{HandleOut, SecurityIn};
use sake::win::step::{self, Step};
use sake::win::{Pending, Reply, state};
use sake_kernel32_core::pipe::calls::{self, Waiting};
use sake_kernel32_core::pipe::calls::transfer::Transfer;
use sake_kernel32_core::pipe::info::room;
use sake_kernel32_core::pipe::link::{Built, Link, Mode};
use sake_kernel32_core::pipe::rights::Rights;

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "CreatePipe", portable create_pipe),
    Api { widths: Widths::Narrow, ..api!(Kernel32, "PeekNamedPipe", step(calls) calls::ops::PeekNamedPipe<FoldedPath>) },
];

/// パイプの処理の一手を返事にする。待つなら呼んだスレッドを [`Pending::Pipe`] で待たせる。
///
/// # 契約
/// - 拒む: 待ちを始められなければ `End`、処理の関数の止まり方 ([`step::concluded`])
/// - 後: 済めば答え。済まなければ起こす合図で待たせる @test(sake::guests pipe::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`calls::start`] に従う
pub(crate) fn stepped(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, stepped: calls::Stepped) -> Result<Reply, End> {
    let (wait, Waiting { outs, notice }) = match stepped {
        Ok(Step::Done(answer)) => return step::concluded(ctx, api, Ok(answer)),
        Ok(Step::Ask(wait, next)) => (wait, next),
        Err(halt) => return step::concluded(ctx, api, Err(halt)),
    };
    let thread = ctx.thread();
    match or_limit(ctx.env().kernel.wait(thread, wait.signals.as_slice(), wait.mode, wait.deadline, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Pipe { outs, notice })),
        Ok(WaitStart::Done(_)) => Err(state("パイプを待つ合図が待つ前に届いている")),
        Err(resource) => Err(End::Limit(resource)),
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

/// パイプの端の ReadFile か WriteFile ([`calls::transfer::transfer`])。
///
/// # Errors
///
/// 処理の関数の止まり方。
pub(super) fn transfer(ctx: &mut Ctx<'_, '_, Kernel32>, transfer: Transfer) -> Result<Reply, End> {
    let api = if transfer.reading { "ReadFile" } else { "WriteFile" };
    let outcome = calls::transfer::transfer(ctx, transfer);
    stepped(ctx, api, outcome)
}

/// パイプの端 `end` の FlushFileBuffers ([`calls::transfer::flush`])。
///
/// # Errors
///
/// 処理の関数の止まり方。
pub(super) fn flush(ctx: &mut Ctx<'_, '_, Kernel32>, end: EndKey) -> Result<Reply, End> {
    let outcome = calls::transfer::flush(ctx, end);
    stepped(ctx, "FlushFileBuffers", outcome)
}

/// パイプの待ちが解けた ([`calls::resume`])。
///
/// # 契約
/// - 拒む: [`calls::resume`] の拒むもの
/// - 後: 覚えてある答えの返事 @test(sake::guests pipe::the_default_host_matches_windows)
pub(crate) fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, outs: Outs, notice: Option<Notice>, outcome: WaitOutcome) -> Result<Reply, End> {
    let resumed = calls::resume(ctx, Waiting { outs, notice }, outcome.into());
    stepped(ctx, "ReadFile", resumed)
}
