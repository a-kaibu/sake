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
    api!(Shlwapi, "SHAutoComplete", sh_auto_complete),
];

/// SHACF_FILESYS_ONLY。
const SHACF_FILESYS_ONLY: u32 = 0x0000_0010;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;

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
    if flags != SHACF_FILESYS_ONLY {
        return Err(unsupported(API, ShlwapiCase::UnmeasuredAutoCompleteFlags));
    }
    if !needs::own_edit(ctx, Hwnd(hwnd), at.thread) {
        return Err(unsupported(API, ShlwapiCase::UnmeasuredAutoCompleteWindow));
    }
    if needs::com_initialized(ctx, at.thread) {
        return Err(unsupported(API, ShlwapiCase::AutoCompleteWithCom));
    }
    ctx.fail(WinError::TOO_MANY_POSTS, E_OUTOFMEMORY)
}
