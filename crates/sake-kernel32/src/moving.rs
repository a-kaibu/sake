//! 読み書きの関数の要求 ([`Moving`]) の運び手。

use core::fmt::Debug;

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::abi::{self, Guest};
use sake::win::ctx::Ctx;
use sake::win::error::{Side, WinError};
use sake::win::handles::Object;
use sake::win::api::FALSE;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::file::transfer;
use sake::win::kernel32::overlapped::Status;
use sake::win::leaf::Requests;
use sake::win::report::Report;
use sake::win::step::truncating::truncated;
use sake::win::step::{Arrived, Carried, Keep, Port};
use sake::win::{Reply, state};
use sake_cpu::exec::Access;
use sake_kernel32_core::notice::Area;
use sake_kernel32_core::pipe::calls::transfer::Transfer as PipeTransfer;
use sake_save::Save;
use sake_winfiles::readwrite::{Moving, Request};
use sake_winfiles::transferring::Asked;

use crate::notice::finished;

/// 読み書きの要求の運び手。
pub(crate) struct Mover;

/// バッファへの触れ方。読むならバッファへ書き、書くならバッファから読む。
const fn access(reading: bool) -> Access {
    if reading { Access::Write } else { Access::Read }
}

impl Port<Kernel32, Moving> for Mover {
    fn carry<N: Save + Clone + Debug + 'static>(asked: Moving, ctx: &mut Ctx<'_, '_, Kernel32>, _: &mut Requests<'_, '_>, keep: Keep<N>) -> Result<Carried<core::convert::Infallible, N>, End> {
        let api = keep.api();
        Ok(Carried::Later(match asked {
            Moving::Truncate(asked) => truncated(ctx, asked)?,
            Moving::Returned { asked, reading } => transfer(ctx, api, asked, access(reading), Report::Returned)?,
            Moving::Overlapped(Request { asked: Asked { handle, buffer, len }, count, overlapped, reading }) => {
                crate::overlapped::transfer(ctx, api, [handle.0, buffer.get(), len, count.get(), overlapped.get()], access(reading))?
            }
            Moving::Counted(request) => counted(ctx, api, request)?,
        }))
    }

    fn received(_: Arrived<'_>) -> Result<core::convert::Infallible, End> {
        Err(state("続きの無い要求に答えが届いた"))
    }
}

/// 転送量を番地へ書く読み書き。転送量は処理が 0 にしてある。
///
/// # 契約
/// - 拒む: [`crate::pipe::transfer`]・[`transfer`] の拒むもの
/// - 後: パイプは [`crate::pipe::transfer`]、NUL は [`null_transfer`]、他は [`transfer`] の答え (転送量を番地へ書いて真偽を返す) @test(short_transfers_are_continued_until_the_request_is_whole) @test(sake::guests asyncio::the_default_host_matches_windows)
fn counted(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, Request { asked, count, overlapped, reading }: Request) -> Result<Reply, End> {
    let Asked { handle, buffer, len } = asked;
    let area = match overlapped.get() {
        0 => None,
        given => match crate::notice::begun(ctx, given)? {
            Ok(area) => Some(area),
            Err(reply) => return Ok(reply),
        },
    };
    match ctx.core().handles.get(handle) {
        Some(Object::Pipe(end)) => crate::pipe::transfer(ctx, PipeTransfer { end, reading, buffer, len, count, area }),
        Some(Object::Null) => null_transfer(ctx, reading, (buffer, len), count, area),
        _ => transfer(ctx, api, asked, access(reading), Report::Counted(count)),
    }
}

/// 読む先のバッファの全体に書けないときの最後のエラー。
///
/// # 契約
/// - 拒む: ゲストの誤りでない失敗なら `End`
/// - 後: 長さ 0 (番地を見ない) か全体に書けるなら `None`、他は触れない理由の誤り @test(sake::guests overlapedge::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, u32) -> Result<Option<WinError>, End>)]
fn unwritable(ctx: &mut Ctx<'_, '_, Kernel32>, buffer: Va, len: u32) -> Result<Option<WinError>, End> {
    if len == 0 {
        return Ok(None);
    }
    Ok(abi::probe(ctx.process(), ctx.env(), buffer, host_len(len), Access::Write).or_fault()?.err().map(|fault| WinError::of_buffer(fault, Side::Out)))
}

/// NUL の装置の読み書き。
///
/// # 契約
/// - 拒む: [`notice::placed`] の拒むもの
/// - 後: 読み出しは、バッファに触れなければ ERROR_NOACCESS、OVERLAPPED があれば長さ 0 でも ERROR_HANDLE_EOF で FALSE、無ければ 0 バイトで TRUE。書き込みは、中身に触れずに全てを書いたことにして TRUE。どちらも位置を動かさない @test(sake::guests nuldevice::the_default_host_matches_windows) @test(sake::guests overlapedge::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, bool, (Va, u32), Va, Option<Area>) -> Result<Reply, End>)]
fn null_transfer(ctx: &mut Ctx<'_, '_, Kernel32>, reading: bool, (buffer, len): (Va, u32), count: Va, area: Option<Area>) -> Result<Reply, End> {
    if reading && let Some(error) = unwritable(ctx, buffer, len)? {
        return ctx.fail(error, FALSE);
    }
    let notice = match crate::notice::placed(ctx, area, reading)? {
        Ok(notice) => notice,
        Err(error) => return ctx.fail(error, FALSE),
    };
    if reading {
        return finished(ctx, notice, if notice.is_some() { Status::EndOfFile } else { Status::Success }, 0);
    }
    if count.get() != 0
        && let Err(reply) = ctx.write_or_raise(count, &len.to_le_bytes())?
    {
        return Ok(reply);
    }
    finished(ctx, notice, Status::Success, len)
}
