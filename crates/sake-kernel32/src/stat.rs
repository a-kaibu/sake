//! ファイルの情報の関数の表と、名前で尋ねる `GetFileAttributesEx`。
//!
//! 開いたハンドルの情報と時刻は [`sake_winfiles::info`] にある。属性は GetFileAttributes と同じ
//! ([`crate::win::kernel32::folders`])。成功は最後のエラーを変えず、失敗は何も書かない (guest/attrex.golden)。

use sake::win::kernel32::look::Kind;
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::args::Number;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::informing::informing;
use sake::win::kernel32::stat::file_time;
use crate::folders::Chars;
use crate::look::{Looked, length_of, look};
use sake::win::Reply;
use sake_winfiles::info::{get_file_information_by_handle, get_file_information_by_handle_ex, get_file_time, set_file_time};
use sake_winfiles::info::layout::{attribute_data, bytes_of};

/// ファイルの情報の関数。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "GetFileAttributesExA", get_file_attributes_ex_a),
    api!(Kernel32, "GetFileAttributesExW", portable get_file_attributes_ex_w),
    api!(Kernel32, "GetFileInformationByHandle", pure(informing) get_file_information_by_handle),
    api!(Kernel32, "GetFileInformationByHandleEx", pure(informing) get_file_information_by_handle_ex),
    api!(Kernel32, "GetFileTime", narrow pure(informing) get_file_time),
    api!(Kernel32, "SetFileTime", pure(informing) set_file_time),
];

/// GetFileExInfoStandard。
const STANDARD: u32 = 0;

/// A 版か W 版の GetFileAttributesEx の答え。
///
/// # 契約
/// - 拒む: [`look`] の拒む名前
/// - 後: 水準が 0 でなければ (名前より先に) ERROR_INVALID_PARAMETER、NULL か空の名前は ERROR_PATH_NOT_FOUND、無いか名前の誤りは GetFileAttributesW と同じ最後のエラーで FALSE。有れば属性・時刻・長さ (ディレクトリは 0) を書いて TRUE (最後のエラーは変えない) @test(sake::guests attrex::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, (Va, Number, Va)) -> Result<Reply, End>)]
fn get_file_attributes_ex(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (name, level, out): (Va, Number, Va)) -> Result<Reply, End> {
    if level.0 != STANDARD {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if name.get() == 0 {
        return ctx.fail(WinError::PATH_NOT_FOUND, FALSE);
    }
    let seen = match look(ctx, api, name.get(), chars)? {
        Looked::There(seen) => seen,
        Looked::Fail(error) => return ctx.fail(error, FALSE),
        Looked::Raise(reply) => return Ok(reply),
    };
    let len = match seen.kind {
        Kind::File => length_of(ctx, &seen.path).map_err(End::Host)?,
        Kind::Directory => 0,
    };
    let now = file_time(ctx);
    let stamp = ctx.parts().1.files.stamp(&seen.path.folded(), now);
    if let Err(reply) = ctx.write_or_raise(out, &bytes_of(&attribute_data(seen.attributes, stamp, len)))? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: `get_file_attributes_ex` の拒むもの
/// - 後: `get_file_attributes_ex` の答え (名前は ANSI) @test(sake::guests attrex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `get_file_attributes_ex` の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Number, Va)) -> Result<Reply, End>)]
fn get_file_attributes_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Number, Va)) -> Result<Reply, End> {
    get_file_attributes_ex(ctx, "GetFileAttributesExA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: GetFileAttributesExA と同じ
/// - 後: GetFileAttributesExA と同じ (名前は UTF-16) @test(sake::guests attrex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `get_file_attributes_ex` の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Number, Va)) -> Result<Reply, End>)]
fn get_file_attributes_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Number, Va)) -> Result<Reply, End> {
    get_file_attributes_ex(ctx, "GetFileAttributesExW", Chars::Wide, args)
}
