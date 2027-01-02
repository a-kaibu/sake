//! ファイルの長さを変える要求 ([`Truncate`]) の運び方。済んだ後は読み書きの終端と同じ扱いになるので、続きを持たない。

use core::fmt::Debug;

use sake_save::Save;
use sake_winfiles::truncating::{Answering, Truncate, Truncating};

use super::{Arrived, Carried, Carry, Keep};
use crate::end::End;
use crate::host::{FoldedPath, Transfer};
use crate::win::ctx::{Ctx, DllState};
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::file::{issue, refuse};
use crate::win::kernel32::mapping::shell::held;
use crate::win::kernel32::pipe::{EndKey, Rights};
use crate::win::report::{Progress, Report};
use crate::win::{Direction, Outgoing, Pending, Reply, state};
use sake_winapi::step::Halt;

impl<D: DllState> Truncating for Ctx<'_, '_, D> {
    fn pipe_writable(&self, end: EndKey) -> Result<bool, Halt> {
        Ok(self.view().own.kernel32.pipes.rights(end).map_err(Halt::Broken)?.has(Rights::WRITE))
    }

    fn mapped_size(&self, path: &FoldedPath) -> Option<u32> {
        held(self, path)
    }
}

/// `asked` の長さにする要求を出して、呼び出し元のスレッドを待たせる。
///
/// # 契約
/// - 拒む: ファイルの状態が無いか、[`issue`] の拒むもの
/// - 後: 要求を作れなければ ERROR_NO_SYSTEM_RESOURCES で失敗の値。他は待つ返事で、済めば位置も最後のエラーも変えずに 0 バイトの転送の値 @test(sake::guests setend::the_default_host_matches_windows) @test(sake::guests lfile::the_default_host_matches_windows)
pub fn truncated(ctx: &mut Ctx<'_, '_, Kernel32>, Truncate { file, len, answering }: Truncate) -> Result<Reply, End> {
    let report = match answering {
        Answering::Flag => Report::Flag,
        Answering::Returned => Report::Returned,
    };
    let token = ctx.core().files.get(file).ok_or(state("ハンドルの指すファイルが無い"))?.token();
    let Some(io) = issue(ctx, Outgoing::Storage(Transfer::Resize { file: token, len }), Some(file))? else {
        return refuse(ctx, "SetEndOfFile", report, WinError::NO_SYSTEM_RESOURCES);
    };
    let direction = Direction::Resize { len };
    Ok(Reply::Block(Pending::Transfer { io, direction, file: Some(file), progress: Progress { done: 0, report }, error: None, fault: None, settled: false }))
}

impl<D: DllState> Carry<D> for Truncate {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D>, _: Keep<N>) -> Result<Carried<Self::Reply, N>, End> {
        Ok(Carried::Later(truncated(&mut ctx.base::<Kernel32>(), self)?))
    }

    fn received(_: Arrived<'_>) -> Result<Self::Reply, End> {
        Err(state("続きの無い要求に答えが届いた"))
    }
}
