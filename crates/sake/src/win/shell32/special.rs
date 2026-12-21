//! 特別なフォルダー (shell32 の `SHGetSpecialFolderPathA`)。
//!
//! 全て Windows 実機 (guest/krkrpaths.golden) で測った。
//! - SHGetSpecialFolderPathA: CSIDL_PERSONAL は `C:\Users\<利用者>\Documents`、CSIDL_APPDATA は
//!   `C:\Users\<利用者>\AppData\Roaming` を書いて TRUE。成功しても最後のエラーは ERROR_NO_TOKEN になる。
//!   利用者の名前は機械ごとなので、sake の利用者は `sake` とする。

use crate::win::cases::Shell32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::ctx::Ctx;
use crate::win::shell32::Shell32;
use crate::win::{Reply};
use crate::end::End;
use crate::guest::Va;

/// 特別なフォルダーの関数。
pub static APIS: [Api; 1] = [
    api!(Shell32, "SHGetSpecialFolderPathA", sh_get_special_folder_path_a),
];

/// 文書のフォルダー (CSIDL_PERSONAL)。
const CSIDL_PERSONAL: u32 = 5;
/// 利用者ごとのアプリケーションのデータ (CSIDL_APPDATA)。
const CSIDL_APPDATA: u32 = 0x1A;

/// 特別なフォルダー `folder` の道筋。
///
/// # 契約
/// - 拒む: 測った CSIDL_PERSONAL・CSIDL_APPDATA でなければ `None`
/// - 後: 利用者 `sake` のその道筋 @test(sake::guests krkrpaths::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(u32) -> Option<&[u8]>)]
const fn folder_path(folder: u32) -> Option<&'static [u8]> {
    match folder {
        CSIDL_PERSONAL => Some(b"C:\\Users\\sake\\Documents"),
        CSIDL_APPDATA => Some(b"C:\\Users\\sake\\AppData\\Roaming"),
        _ => None,
    }
}

/// # 契約
/// - 拒む: 測った二つでないフォルダーと作る指定 (fCreate) は `Unsupported`
/// - 後: 道筋と終わりの 0 を書いて TRUE、最後のエラーは ERROR_NO_TOKEN。書けない入れ物は access violation @test(sake::guests krkrpaths::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 道筋を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn sh_get_special_folder_path_a(ctx: &mut Ctx<'_, '_, Shell32>, (_owner, path, folder, create): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SHGetSpecialFolderPathA";
    let at = ctx.at();
    let Some(text) = folder_path(folder) else {
        return Err(unsupported(API, Shell32Case::UnmeasuredFolder));
    };
    if create != 0 {
        return Err(unsupported(API, Shell32Case::CreateFlag));
    }
    let mut bytes = text.to_vec();
    bytes.push(0);
    // 実機は書けない入れ物を access violation とする (membad プローブの shsp.badbuf)。
    if let Err(reply) = abi::write_bytes(ctx.process(), ctx.env(), Va::new(path), &bytes).or_raise(at)? {
        return Ok(reply);
    }
    ctx.set_last_error(WinError::NO_TOKEN)?;
    Ok(Reply::Return(TRUE))
}
