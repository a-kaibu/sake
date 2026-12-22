//! ファイルの種類のアイコン (shell32 の `SHGetFileInfoA`)。
//!
//! 全て Windows 実機 (guest/shdir.golden、808) で測った。体験版 c02c の Inno Setup の形: ディレクトリの属性と
//! SHGFI_ICONLOCATION | SHGFI_USEFILEATTRIBUTES。
//! - アイコンの在る所 `C:\Windows\system32\imageres.dll` とその番号を SHFILEINFOA に書いて 1、最後のエラーは 0。ハンドルと属性は 0、
//!   種類の名前は空。在る所の名前の後ろと種類の名前の後ろのバイトには触れない。
//! - 番号は、名前が在れば何でも -3 (ディレクトリのアイコン)、空の名前は -1033。SHGFI_SMALLICON と SHGFI_OPENICON と大きさ
//!   (cbFileInfo) は答えを変えない。
//! - SHGFI_USEFILEATTRIBUTES が無く、名前のものが無ければ、SHFILEINFOA に触れずに 0 と ERROR_FILE_NOT_FOUND。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Shell32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::shell32::Shell32;

/// ファイルの種類のアイコンの関数。
pub static APIS: [Api; 1] = [
    api!(Shell32, "SHGetFileInfoA", sh_get_file_info_a),
];

/// FILE_ATTRIBUTE_DIRECTORY。
const DIRECTORY: u32 = 0x10;
/// SHGFI_SMALLICON。
const SMALL_ICON: u32 = 0x0001;
/// SHGFI_OPENICON。
const OPEN_ICON: u32 = 0x0002;
/// SHGFI_USEFILEATTRIBUTES。
const USE_ATTRIBUTES: u32 = 0x0010;
/// SHGFI_ICONLOCATION。
const ICON_LOCATION: u32 = 0x1000;
/// SHFILEINFOA の szDisplayName の位置。
const DISPLAY_AT: u32 = 12;
/// SHFILEINFOA の szTypeName の位置。
const TYPE_AT: u32 = 272;
/// アイコンの在る所。
const LOCATION: &[u8] = b"C:\\Windows\\system32\\imageres.dll\0";
/// ディレクトリのアイコンの番号。
const DIRECTORY_ICON: i32 = -3;
/// 空の名前のアイコンの番号。
const EMPTY_ICON: i32 = -1033;
/// 名前の長さの上限 (MAX_PATH)。
const MAX_PATH: usize = 260;

/// 測った呼び出しの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Request {
    /// 属性だけからアイコンの在る所を答える (この番号)。
    Location(i32),
    /// 在るものを見る。
    Existing,
}

/// 属性 `attributes` と旗 `flags` と、名前が空か (`empty`) の呼び出しの種類。
///
/// # 契約
/// - 拒む: SHGFI_ICONLOCATION と (SHGFI_USEFILEATTRIBUTES のときの SHGFI_SMALLICON か SHGFI_OPENICON) の他の旗、ディレクトリでない属性、SHGFI_USEFILEATTRIBUTES の無い空の名前 (Windows で測っていない) なら `UnmeasuredFileInfo`
/// - 後: SHGFI_USEFILEATTRIBUTES があれば番号 -3 か、空の名前なら -1033。無ければ在るものを見る @test(sake::guests shdir::the_default_host_matches_windows) @kani(shell_file_info_request)
///
/// 篩型で絞らない: 属性と旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, bool) -> Result<Request, Shell32Case>)]
pub(in crate::win) const fn request(attributes: u32, flags: u32, empty: bool) -> Result<Request, Shell32Case> {
    const LOCATED: u32 = ICON_LOCATION | USE_ATTRIBUTES;
    const SMALL: u32 = LOCATED | SMALL_ICON;
    const OPEN: u32 = LOCATED | OPEN_ICON;
    match (attributes, flags, empty) {
        (DIRECTORY, LOCATED | SMALL | OPEN, false) => Ok(Request::Location(DIRECTORY_ICON)),
        (DIRECTORY, LOCATED, true) => Ok(Request::Location(EMPTY_ICON)),
        (DIRECTORY, ICON_LOCATION, false) => Ok(Request::Existing),
        _ => Err(Shell32Case::UnmeasuredFileInfo),
    }
}

/// `SHGetFileInfoA(名前, 属性, SHFILEINFOA, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 読めないか長すぎる名前、[`request`] の拒む呼び出し、SHGFI_USEFILEATTRIBUTES の無い、在るか途中の無い名前 (Windows で測っていない)、書けない SHFILEINFOA は `Unsupported`
/// - 後: [`Request::Location`] はアイコンのハンドル 0・番号・属性 0・在る所の名前・空の種類の名前を書いて 1、最後のエラーは 0。無い名前は何も書かずに 0 と ERROR_FILE_NOT_FOUND @test(sake::guests shdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — SHFILEINFOA を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn sh_get_file_info_a(ctx: &mut Ctx<'_, '_, Shell32>, (path, attributes, info, _size, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SHGetFileInfoA";
    let too_long = unsupported(API, Shell32Case::UnreadableFileInfoName);
    let name = abi::read_name(ctx.process(), ctx.env(), Va::new(path), MAX_PATH, too_long).or_unsupported(API, Shell32Case::UnreadableFileInfoName)?;
    let index = match request(attributes, flags, name.is_empty()).map_err(|case| unsupported(API, case))? {
        Request::Location(index) => index,
        Request::Existing => {
            if super::needs::path_error(ctx, API, path)? != Some(WinError::FILE_NOT_FOUND) {
                return Err(unsupported(API, Shell32Case::UnmeasuredFileInfo));
            }
            return ctx.fail(WinError::FILE_NOT_FOUND, FALSE);
        }
    };
    let mut head = [0u8; 12];
    head[4..8].copy_from_slice(&index.to_le_bytes());
    let info = Va::new(info);
    for (at, bytes) in [(0, head.as_slice()), (DISPLAY_AT, LOCATION), (TYPE_AT, &[0])] {
        abi::write_bytes(ctx.process(), ctx.env(), info.wrapping_add(at), bytes).or_unsupported(API, Shell32Case::UnwritableFileInfo)?;
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(TRUE))
}
