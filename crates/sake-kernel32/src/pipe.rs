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
pub mod waits;

use kome::{Interruptible, WaitOutcome, WaitStart};
use sake::end::{End, or_limit};
use sake::host::FoldedPath;
use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::notice::Notice;
use sake::win::kernel32::pipe::calls::calls;
use sake::win::kernel32::pipe::Outs;
use sake::win::step::{self, Step};
use sake::win::{Pending, Reply, state};
use sake_kernel32_core::pipe::calls::{self, Waiting};
use sake_kernel32_core::pipe::calls::transfer::Transfer;
use sake::win::kernel32::pipe::naming::naming;
use sake_kernel32_core::pipe::naming::create_pipe;

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "CreatePipe", pure(naming) create_pipe::<FoldedPath>),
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

/// パイプの待ちが解けた ([`calls::resume`])。
///
/// # 契約
/// - 拒む: [`calls::resume`] の拒むもの
/// - 後: 覚えてある答えの返事 @test(sake::guests pipe::the_default_host_matches_windows)
pub(crate) fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, outs: Outs, notice: Option<Notice>, outcome: WaitOutcome) -> Result<Reply, End> {
    let resumed = calls::resume(ctx, Waiting { outs, notice }, outcome.into());
    stepped(ctx, "ReadFile", resumed)
}
