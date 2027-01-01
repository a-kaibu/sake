//! 16 ビットの Windows から残るファイルの関数 (kernel32 の `_lopen`・`_lcreat`・`_lclose`・`_lread`・`_hread`・`_lwrite`・
//! `_hwrite`・`_llseek`)。
//!
//! どれも今のファイルの関数の上に乗る。開く・作る・位置を動かす関数は [`sake_winfiles::hfile`]。失敗は HFILE_ERROR (-1) を
//! 返し、読み書きは転送量そのものを返す。長さ 0 の書き込みは何も書かずにファイルの長さを今の位置にする (guest/lfile.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, api};
use sake::win::args::{DataLength, Hfile};
use sake::win::ctx::Ctx;
use sake::win::handles::Handle;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::file::{Asked, transfer};
use sake::win::kernel32::opening::creating;
use sake::win::kernel32::seeking::seeking;
use sake::win::report::{HFILE_ERROR, Report};
use sake_cpu::exec::Access;
use sake_winfiles::hfile as winfiles;

use crate::close::close_handle;
use crate::file::resize;

/// 関数の表。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "_hread", hread),
    api!(Kernel32, "_hwrite", hwrite),
    api!(Kernel32, "_lclose", lclose),
    api!(Kernel32, "_lcreat", narrow pure(creating) winfiles::lcreat),
    api!(Kernel32, "_llseek", narrow pure(seeking) winfiles::llseek),
    api!(Kernel32, "_lopen", narrow pure(creating) winfiles::lopen),
    api!(Kernel32, "_lread", lread),
    api!(Kernel32, "_lwrite", lwrite),
];

/// CloseHandle の答え `closed` の、`_lclose` の答え。
///
/// # 契約
/// - 後: FALSE は HFILE_ERROR、他は 0 @kani(hfile_closed) @test(sake::guests lfile::the_default_host_matches_windows)
#[flux_rs::spec(fn(u32) -> u32{v: v == 0 || v == 0xFFFF_FFFF})]
const fn closed(closed: u32) -> u32 {
    if closed == FALSE { HFILE_ERROR } else { 0 }
}

/// 開いたファイルを閉じる。
///
/// # 契約
/// - 拒む: `close_handle` の拒むもの
/// - 後: CloseHandle が閉じれば 0、断れば HFILE_ERROR (最後のエラーは CloseHandle のもの) @test(sake::guests lfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `close_handle` の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hfile,)) -> Result<Reply, End>)]
fn lclose(ctx: &mut Ctx<'_, '_, Kernel32>, (file,): (Hfile,)) -> Result<Reply, End> {
    Ok(match close_handle(ctx, (Handle(file.0),))? {
        Reply::Return(value) => Reply::Return(closed(value)),
        reply @ (Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Fiber(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_)) => reply,
    })
}

/// 今の位置へ書く (`_lwrite` と `_hwrite`)。
///
/// # 契約
/// - 拒む: `resize` と `transfer` の拒むもの
/// - 後: 長さ 0 はファイルの長さを今の位置にして 0、他は書いた数。失敗は HFILE_ERROR @test(sake::guests lfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `resize` か `transfer` の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, (Hfile, Va, DataLength)) -> Result<Reply, End>)]
fn write(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, (file, buffer, bytes): (Hfile, Va, DataLength)) -> Result<Reply, End> {
    if bytes.0 == 0 {
        return resize(ctx, api, file.0, Report::Returned);
    }
    transfer(ctx, api, Asked { handle: Handle(file.0), buffer, len: bytes.0 }, Access::Read, Report::Returned)
}

/// 今の位置から読む。
///
/// # 契約
/// - 拒む: `transfer` の拒むもの
/// - 後: `transfer` の答え (読んだ数、失敗は HFILE_ERROR) @test(sake::guests lfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `transfer` の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hfile, Va, DataLength)) -> Result<Reply, End>)]
fn lread(ctx: &mut Ctx<'_, '_, Kernel32>, (file, buffer, bytes): (Hfile, Va, DataLength)) -> Result<Reply, End> {
    transfer(ctx, "_lread", Asked { handle: Handle(file.0), buffer, len: bytes.0 }, Access::Write, Report::Returned)
}

/// 今の位置から読む (`_lread` と同じ)。
///
/// # 契約
/// - 拒む: `transfer` の拒むもの
/// - 後: `transfer` の答え (読んだ数、失敗は HFILE_ERROR) @test(sake::guests lfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `transfer` の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hfile, Va, DataLength)) -> Result<Reply, End>)]
fn hread(ctx: &mut Ctx<'_, '_, Kernel32>, (file, buffer, bytes): (Hfile, Va, DataLength)) -> Result<Reply, End> {
    transfer(ctx, "_hread", Asked { handle: Handle(file.0), buffer, len: bytes.0 }, Access::Write, Report::Returned)
}

/// 今の位置へ書く。
///
/// # 契約
/// - 拒む: [`write`] の拒むもの
/// - 後: [`write`] の答え (書いた数、失敗は HFILE_ERROR) @test(sake::guests lfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`write`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hfile, Va, DataLength)) -> Result<Reply, End>)]
fn lwrite(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Hfile, Va, DataLength)) -> Result<Reply, End> {
    write(ctx, "_lwrite", args)
}

/// 今の位置へ書く (`_lwrite` と同じ)。
///
/// # 契約
/// - 拒む: [`write`] の拒むもの
/// - 後: [`write`] の答え (書いた数、失敗は HFILE_ERROR) @test(sake::guests lfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`write`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Hfile, Va, DataLength)) -> Result<Reply, End>)]
fn hwrite(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Hfile, Va, DataLength)) -> Result<Reply, End> {
    write(ctx, "_hwrite", args)
}

#[cfg(kani)]
mod proofs;
