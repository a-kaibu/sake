//! Edit の自動補完 (shlwapi の `SHAutoComplete`)。
//!
//! Windows 実機 (808、guest/comboedit.golden の autocomplete): COM を初期化していないスレッドで、ダイアログの CBS_DROPDOWN の
//! ComboBox の中の Edit に SHAutoComplete(Edit, SHACF_FILESYS_ONLY) を呼ぶと (体験版 206195984562 の WinRAR の自己解凍書庫の
//! 手順)、E_OUTOFMEMORY (0x8007000E) を返し、最後のエラーを 298 (ERROR_TOO_MANY_POSTS) にする。ダイアログの手続きには何も
//! 送らず、Edit の手続き (GWL_WNDPROC) は替えず、新しい DLL (browseui・ieframe・shdocvw・propsys・windows.storage・oleaut32・
//! clbcatq) も読み込まない (二度の実行で同じ)。自動補完のオブジェクトは COM で作るので、作れずに何も付けない。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::ShlwapiCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::Hwnd;

use super::Shlwapi;
use super::needs;

/// Edit の自動補完の関数。
pub static APIS: [Api; 1] = [
    api!(Shlwapi, "SHAutoComplete", sh_auto_complete, loads Unmeasured),
];

/// SHACF_FILESYS_ONLY。
const SHACF_FILESYS_ONLY: u32 = 0x0000_0010;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;

/// 旗 `flags`、このスレッドの Edit か (`edit`)、COM を初期化したか (`com`) から、何も付けない答え。
///
/// # 契約
/// - 拒む: SHACF_FILESYS_ONLY の他の旗、Edit でないウィンドウ、COM を初期化したスレッドは `Err` の使い方 (この順に確かめる)
/// - 後: 測った形なら E_OUTOFMEMORY @kani(autocomplete_refusals) @test(sake::guests comboedit::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, bool, bool) -> Result<u32, ShlwapiCase>)]
pub(super) const fn unattached(flags: u32, edit: bool, com: bool) -> Result<u32, ShlwapiCase> {
    if flags != SHACF_FILESYS_ONLY {
        return Err(ShlwapiCase::UnmeasuredAutoCompleteFlags);
    }
    if !edit {
        return Err(ShlwapiCase::UnmeasuredAutoCompleteWindow);
    }
    if com {
        return Err(ShlwapiCase::AutoCompleteWithCom);
    }
    Ok(E_OUTOFMEMORY)
}

#[cfg(kani)]
mod proofs;

/// # 契約
/// - 拒む: COM を初期化したスレッド、SHACF_FILESYS_ONLY の他の旗、このスレッドの Edit のコントロールでないウィンドウは `Unsupported`
/// - 後: 何も付けずに E_OUTOFMEMORY を返し、最後のエラーを ERROR_TOO_MANY_POSTS にする @test(sake::guests comboedit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (u32, u32)) -> Result<Reply, End>)]
fn sh_auto_complete(ctx: &mut Ctx<'_, '_, Shlwapi>, (hwnd, flags): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "SHAutoComplete";
    let at = ctx.at();
    let edit = needs::own_edit(ctx, Hwnd(hwnd), at.thread);
    let com = needs::com_initialized(ctx, at.thread);
    let answer = unattached(flags, edit, com).map_err(|case| unsupported(API, case))?;
    ctx.fail(WinError::TOO_MANY_POSTS, answer)
}
