//! 特別なフォルダー (shell32 の `SHGetSpecialFolderPathA`)。道筋の表は [`super::folder`]。
//!
//! Windows 実機 (guest/krkrpaths.golden) で測った: CSIDL_PERSONAL は `C:\Users\<利用者>\Documents`、CSIDL_APPDATA は
//! `C:\Users\<利用者>\AppData\Roaming` を書いて TRUE。最後のエラーは [`super::folder`] の規則。

use crate::win::user32::Hwnd;
use crate::win::args::{Bool32, Csidl};
use crate::win::cases::Shell32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, TRUE, api, unsupported};
use crate::win::ctx::Ctx;
use crate::win::shell32::Shell32;
use crate::win::shell32::folder::{Asked, Folder};
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;

/// 特別なフォルダーの関数。
pub static APIS: [Api; 1] = [
    api!(Shell32, "SHGetSpecialFolderPathA", typed sh_get_special_folder_path_a, loads FolderPath),
];

/// # 契約
/// - 拒む: 測った二つでないフォルダー、作る指定 (fCreate)、書けない入れ物は `Unsupported`
/// - 後: 道筋と終わりの 0 を書いて TRUE、最後のエラーは [`super::folder::found`] の決めるもの @test(sake::guests krkrpaths::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 道筋を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Va, Csidl, Bool32)) -> Result<Reply, End>)]
fn sh_get_special_folder_path_a(ctx: &mut Ctx<'_, '_, Shell32>, (_owner, path, folder, create): (Hwnd, Va, Csidl, Bool32)) -> Result<Reply, End> {
    const API: &str = "SHGetSpecialFolderPathA";
    let Some(found @ (Folder::Documents | Folder::Roaming)) = Folder::of_csidl(folder.0) else {
        return Err(unsupported(API, Shell32Case::UnmeasuredFolder));
    };
    if create.0 != 0 {
        return Err(unsupported(API, Shell32Case::CreateFlag));
    }
    let mut bytes = found.path().into_bytes();
    bytes.push(0);
    if abi::write_bytes(ctx.process(), ctx.env(), path, &bytes).or_fault()?.is_err() {
        return Err(unsupported(API, Shell32Case::UnwritableBuffer));
    }
    super::folder::found(ctx, found, Asked::Current)?;
    Ok(Reply::Return(TRUE))
}
