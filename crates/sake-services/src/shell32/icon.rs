//! ファイルのアイコンを取り出す (shell32 の `ExtractIconA`)。
//!
//! Windows 実機 (guest/seldir.golden、808) で測った、SHGetFileInfoA の答えた在る所から取り出す呼び方と、guest/dxutwin.golden の icon で測った、実行ファイル自身から取り出す呼び方:
//! - imageres.dll の -3 (フォルダー) は、呼ぶたびに共有でない新しいアイコンを返し、最後のエラーは ERROR_RESOURCE_ENUM_USER_STOP。
//! - imageres.dll に無い番号 -31999 は 0 で、最後のエラーは 0。
//! - 無いファイルと途中の無い道筋は 0 と ERROR_FILE_NOT_FOUND、空の名前は 0 と ERROR_INVALID_PARAMETER。
//! - 実行ファイル自身のパスと番号 0 は、最初のアイコンの組から共有でない新しいアイコンを作って返し、最後のエラーは
//!   ERROR_RESOURCE_ENUM_USER_STOP (資源の列挙を番号の所で止める)。

use sake::win::args::{Hinstance, Index};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use crate::shell32::cases::Shell32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::shell32::{Shell32, needs};

#[cfg(kani)]
mod proofs;

/// アイコンを取り出す関数。
pub static APIS: [Api; 1] = [
    api!(Shell32, "ExtractIconA", extract_icon_a),
];

/// 関数の名前。
const API: &str = "ExtractIconA";
/// 名前の長さの上限 (MAX_PATH)。
const MAX_PATH: usize = 260;

/// システムのアイコンの DLL の番号の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SystemIcon {
    /// フォルダー。
    Folder,
    /// 無い番号。
    Absent,
}

/// imageres.dll の番号 `index` のアイコン。
///
/// # 契約
/// - 拒む: -3 と -31999 の他の番号 (Windows で測っていない) は ExtractIconIndex
/// - 後: -3 はフォルダー、-31999 は無い番号 @kani(shell_system_icon)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Result<SystemIcon, Shell32Case>)]
const fn system_icon(index: u32) -> Result<SystemIcon, Shell32Case> {
    match index.cast_signed() {
        super::fileinfo::DIRECTORY_ICON => Ok(SystemIcon::Folder),
        -31999 => Ok(SystemIcon::Absent),
        _ => Err(Shell32Case::ExtractIconIndex),
    }
}

/// 実行ファイル自身のアイコンの番号 `index` を受けるか。
///
/// # 契約
/// - 拒む: 0 でなければ `ExtractIconIndex` (Windows で測っていない)
/// - 後: 0 は受ける @kani(shell_extracts_own_first_icon)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Result<(), Shell32Case>)]
const fn own_icon(index: u32) -> Result<(), Shell32Case> {
    if index == 0 { Ok(()) } else { Err(Shell32Case::ExtractIconIndex) }
}

/// `ExtractIconA(インスタンス, ファイル, 番号)`。インスタンスは答えを変えない。
///
/// # 契約
/// - 拒む: 読めないか長すぎる名前、[`system_icon`] の拒む番号、実行ファイル自身の [`own_icon`] の拒む番号とアイコンの組の無い実行ファイル、imageres.dll でも実行ファイル自身でもない在るファイル (Windows で測っていない)、尽きたハンドルは `Unsupported`
/// - 後: このファイルの頭の規則の答え。imageres.dll なら [`sake_shell32_core::folders::Shown::Icon`] の組を覚えさせる @test(sake::guests oncemarks::the_default_host_matches_windows) @test(sake::guests seldir::the_default_host_matches_windows) @test(sake::guests dxutwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hinstance, Va, Index)) -> Result<Reply, End>)]
fn extract_icon_a(ctx: &mut Ctx<'_, '_, Shell32>, (_instance, file, index): (Hinstance, Va, Index)) -> Result<Reply, End> {
    let unreadable = unsupported(API, Shell32Case::UnreadableIconFile);
    let name = abi::read_name(ctx.process(), ctx.env(), file, MAX_PATH, unreadable).or_unsupported(API, Shell32Case::UnreadableIconFile)?;
    if name.is_empty() {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if needs::exe_path(ctx).is_some_and(|path| path.eq_ignore_ascii_case(&name)) {
        let icon = own_icon(index.0).and_then(|()| needs::first_icon(ctx)).map_err(|case| unsupported(API, case))?;
        return ctx.fail(WinError::RESOURCE_ENUM_USER_STOP, icon);
    }
    if !super::fileinfo::is_location(&name) {
        return match needs::path_kind(ctx, API, file.get())? {
            Err(WinError::FILE_NOT_FOUND | WinError::PATH_NOT_FOUND) => ctx.fail(WinError::FILE_NOT_FOUND, 0),
            _ => Err(unsupported(API, Shell32Case::ExtractIconFile)),
        };
    }
    let icon = system_icon(index.0).map_err(|case| unsupported(API, case))?;
    ctx.dll_mut().lookups.shown(sake_shell32_core::folders::Shown::Icon);
    match icon {
        SystemIcon::Absent => ctx.fail(WinError::SUCCESS, 0),
        SystemIcon::Folder => {
            let icon = needs::folder_icon(ctx).ok_or(unsupported(API, Shell32Case::IconHandlesExhausted))?;
            ctx.fail(WinError::RESOURCE_ENUM_USER_STOP, icon)
        }
    }
}
