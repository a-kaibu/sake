//! 書く前の道筋の用意 (shell32 の `SHPathPrepareForWriteA`)。
//!
//! 日本語版 Windows 実機 (808、guest/pathwrite.golden、固定のドライブの道筋) で測った規則:
//! - 在るフォルダー (根も、終わりの `\\` のあるものも) は、最初の呼び出しでも (guest/wizlist.ja-golden) S_OK で、最後のエラーは ERROR_INVALID_PARAMETER。
//! - 無い道筋は、最後の一つだけが無くても HRESULT_FROM_WIN32 (ERROR_PATH_NOT_FOUND) で、何も作らない。最後のエラーは
//!   ERROR_PATH_NOT_FOUND だが、プロセスで最初の呼び出しだけは 0。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::user32::Hwnd;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{Ansi, Flags, TextIn};
use crate::win::cases::Shell32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::look::Kind;
use crate::win::shell32::folder::Shown;
use crate::win::shell32::{Shell32, needs};

/// 道筋の用意の関数。
pub static APIS: [Api; 1] = [
    api!(Shell32, "SHPathPrepareForWriteA", sh_path_prepare_for_write_a),
];

const API: &str = "SHPathPrepareForWriteA";
/// S_OK。
const S_OK: u32 = 0;
/// HRESULT_FROM_WIN32 (ERROR_PATH_NOT_FOUND)。
const PATH_NOT_FOUND: u32 = 0x8007_0003;

/// 道筋の種類か無いときのエラー (`found`) と、プロセスで最初の呼び出しか (`first`) からの、答えと最後のエラー。
///
/// # 契約
/// - 拒む: ファイルと、無い・途中が無い以外のエラーは `None`
/// - 後: 在るフォルダーは S_OK と ERROR_INVALID_PARAMETER、無ければ 0x80070003 と、最初なら 0、後は ERROR_PATH_NOT_FOUND @kani(shell_prepare_answers)
///
/// 篩型で絞らない: 種類とエラーはどの値でも (分けるだけ)
#[must_use]
#[flux_rs::spec(fn(Result<Kind, WinError>, bool) -> Option<(u32, WinError)>)]
const fn answer(found: Result<Kind, WinError>, first: bool) -> Option<(u32, WinError)> {
    match (found, first) {
        (Ok(Kind::Directory), _) => Some((S_OK, WinError::INVALID_PARAMETER)),
        (Err(WinError::FILE_NOT_FOUND | WinError::PATH_NOT_FOUND), true) => Some((PATH_NOT_FOUND, WinError::SUCCESS)),
        (Err(WinError::FILE_NOT_FOUND | WinError::PATH_NOT_FOUND), false) => Some((PATH_NOT_FOUND, WinError::PATH_NOT_FOUND)),
        (Ok(Kind::File) | Err(_), _) => None,
    }
}

/// `SHPathPrepareForWriteA(持ち主, 見る所, 道筋, 旗)`。
///
/// # 契約
/// - 拒む: 0 でない持ち主・見る所・旗、[`needs::path_kind`] と [`answer`] の拒むものは `End`
/// - 後: [`answer`] の答えと最後のエラー。何も作らないが、無い道筋は [`Shown::Icon`] の組を覚えさせる @test(sake::guests oncemarks::the_default_host_matches_windows) @test(sake::guests pathwrite::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Va, TextIn<Ansi>, Flags)) -> Result<Reply, End>)]
fn sh_path_prepare_for_write_a(ctx: &mut Ctx<'_, '_, Shell32>, (owner, site, path, flags): (Hwnd, Va, TextIn<Ansi>, Flags)) -> Result<Reply, End> {
    let (owner, site, path, flags) = (owner.0, site.get(), path.va().get(), flags.0);
    let refused = || unsupported(API, Shell32Case::UnmeasuredPrepare);
    if (owner, site, flags) != (0, 0, 0) {
        return Err(refused());
    }
    let found = needs::path_kind(ctx, API, path)?;
    let (value, error) = answer(found, !ctx.dll().path_prepared).ok_or_else(refused)?;
    ctx.dll_mut().path_prepared = true;
    if found.is_err() {
        ctx.dll_mut().lookups.shown(Shown::Icon);
    }
    ctx.set_last_error(error)?;
    Ok(Reply::Return(value))
}
