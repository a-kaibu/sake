//! 手続きを据える関数と、手続きへ直に知らせる関数。

use sake_num::{Absent, OrAbsent};
use sake::win::args::{Flags, Fourcc, MessageNumber, MmioHandle, Param};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use super::super::Winmm;
use super::*;
use sake_winmm_core::mmio::procs::Installation;

/// mmioInstallIOProcA と mmioInstallIOProcW の処理 (手続きの表は一つ)。
///
/// # 契約
/// - 拒む: 測っていない旗は `OtherMmioFlags`。境界の入口が尽きたら `Unsupported`
/// - 後: 据えれば渡した手続き (NULL は据えずに NULL)、外せば外した手続き、探せば新しい手続きか winmm の中の 'DOS '・'MEM ' の手続き、無ければ NULL @test(sake::guests mmioproc::the_default_host_matches_windows) @test(sake::guests mmioname::the_default_host_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 新しい入口を足した後で範囲を超えると分かる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, (Fourcc, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn install(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, (code, procedure, flags): (Fourcc, Va, Flags)) -> Result<Reply, End> {
    let request = Request::of(flags.0).ok_or(unsupported(api, WinmmCase::OtherMmioFlags))?;
    first_use(ctx)?;
    let procedures = &mut ctx.dll_mut().mmio.procedures;
    let answer = match request {
        Request::Nothing => 0,
        Request::Install => {
            if procedure.get() != 0 {
                procedures.install(Installation { code: code.0, procedure: procedure.get() });
            }
            procedure.get()
        }
        Request::Remove => procedures.remove(code.0).absent(Absent::NotFound, 0),
        Request::Find => match procedures.find(code.0) {
            Some(found) => found,
            None if code.0 == DISK || code.0 == MEMORY => built_in(ctx, code.0)?,
            None => 0,
        },
    };
    Ok(Reply::Return(answer))
}

/// # 契約
/// - 拒む: [`install`] の拒むもの
/// - 後: [`install`] の答え @test(sake::guests mmioproc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Fourcc, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn mmio_install_io_proc_a(ctx: &mut Ctx<'_, '_, Winmm>, (code, procedure, flags): (Fourcc, Va, Flags)) -> Result<Reply, End> {
    install(ctx, "mmioInstallIOProcA", (code, procedure, flags))
}

/// # 契約
/// - 拒む: [`install`] の拒むもの
/// - 後: [`install`] の答え @test(sake::guests mmiowide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Fourcc, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn mmio_install_io_proc_w(ctx: &mut Ctx<'_, '_, Winmm>, (code, procedure, flags): (Fourcc, Va, Flags)) -> Result<Reply, End> {
    install(ctx, "mmioInstallIOProcW", (code, procedure, flags))
}

/// # 契約
/// - 拒む: 開いていない番号 (NULL の答えは測っていない)、[`begin`] の拒むものは `Unsupported`
/// - 後: 手続きの答え @test(sake::guests mmioproc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (MmioHandle, MessageNumber, Param, Param)) -> Result<Reply, End>)]
pub(super) fn mmio_send_message(ctx: &mut Ctx<'_, '_, Winmm>, (handle, message, first, second): (MmioHandle, MessageNumber, Param, Param)) -> Result<Reply, End> {
    const API: &str = "mmioSendMessage";
    if opened(ctx.dll(), API, handle.0)?.is_none() {
        return Err(unsupported(API, WinmmCase::UnopenedMmio));
    }
    begin(ctx, handle.0, 0, Operation::Send { message: message.0, first: first.0, second: second.0 })
}
