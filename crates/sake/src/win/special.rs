//! 特別なフォルダーと網の名前 (shell32 の `SHGetSpecialFolderPathA`、mpr の `WNetGetUniversalNameA`)。
//!
//! 全て Windows 実機 (guest/krkrpaths.golden) で測った。
//! - SHGetSpecialFolderPathA: CSIDL_PERSONAL は `C:\Users\<利用者>\Documents`、CSIDL_APPDATA は
//!   `C:\Users\<利用者>\AppData\Roaming` を書いて TRUE。成功しても最後のエラーは ERROR_NO_TOKEN になる。
//!   利用者の名前は機械ごとなので、sake の利用者は `sake` とする。
//! - WNetGetUniversalNameA: UNIVERSAL_NAME_INFO_LEVEL で手元のドライブの道筋は、在っても無くても ERROR_NOT_CONNECTED を
//!   返して最後のエラーにも書き、大きさの出力は変えない。

use super::api::{Api, At, TRUE, api, unsupported};
use super::error::WinError;
use super::folders::read_name;
use super::{Env, Reply, Windows};
use crate::end::End;
use crate::guest::Va;

/// 特別なフォルダーと網の名前の関数。
pub static APIS: [Api; 2] = [
    api!("shell32", "SHGetSpecialFolderPathA", sh_get_special_folder_path_a, 4),
    api!("mpr", "WNetGetUniversalNameA", w_net_get_universal_name_a, 4),
];

/// 文書のフォルダー (CSIDL_PERSONAL)。
const CSIDL_PERSONAL: u32 = 5;
/// 利用者ごとのアプリケーションのデータ (CSIDL_APPDATA)。
const CSIDL_APPDATA: u32 = 0x1A;
/// UNC の名前だけを求める段 (UNIVERSAL_NAME_INFO_LEVEL)。
const UNIVERSAL_NAME_INFO_LEVEL: u32 = 1;

/// 特別なフォルダー `folder` の道筋。
///
/// # 契約
/// - 前: なし
/// - 拒む: 測った CSIDL_PERSONAL・CSIDL_APPDATA でなければ `None`
/// - 後: 利用者 `sake` のその道筋 @test(sake::krkrpaths krkrpaths::the_default_host_matches_windows)
const fn folder_path(folder: u32) -> Option<&'static [u8]> {
    match folder {
        CSIDL_PERSONAL => Some(b"C:\\Users\\sake\\Documents"),
        CSIDL_APPDATA => Some(b"C:\\Users\\sake\\AppData\\Roaming"),
        _ => None,
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: 測った二つでないフォルダー、作る指定 (fCreate)、書けない入れ物は `Unsupported`
/// - 後: 道筋と終わりの 0 を書いて TRUE、最後のエラーは ERROR_NO_TOKEN @test(sake::krkrpaths krkrpaths::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 道筋を書いた後で最後のエラーを書く途中で止まる
fn sh_get_special_folder_path_a(win: &mut Windows, env: &mut Env<'_>, at: At, [_owner, path, folder, create]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "SHGetSpecialFolderPathA";
    let Some(text) = folder_path(folder) else {
        return Err(unsupported(API, "測った CSIDL_PERSONAL・CSIDL_APPDATA でないフォルダー"));
    };
    if create != 0 {
        return Err(unsupported(API, "作る指定"));
    }
    let mut bytes = text.to_vec();
    bytes.push(0);
    // 実機は書けない入れ物を access violation とする (membad プローブの shsp.badbuf)。
    if let Err(fault) = env.mem(win.process, |mem| mem.write(Va::new(path), &bytes))? {
        return Ok(Reply::Raise(crate::win::access_violation(at.eip, fault)));
    }
    win.set_last_error(env, at.thread, WinError::NO_TOKEN)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: UNIVERSAL_NAME_INFO_LEVEL でない段、`C:\` で始まらない道筋、読めない道筋は `Unsupported`
/// - 後: ERROR_NOT_CONNECTED を返して最後のエラーにも書く。入れ物と大きさの出力は変えない @test(sake::krkrpaths krkrpaths::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn w_net_get_universal_name_a(win: &mut Windows, env: &mut Env<'_>, at: At, [local, level, _buffer, _size]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "WNetGetUniversalNameA";
    if level != UNIVERSAL_NAME_INFO_LEVEL {
        return Err(unsupported(API, "UNIVERSAL_NAME_INFO_LEVEL でない段"));
    }
    let Ok(text) = read_name(win, env, at, API, local)? else {
        return Err(unsupported(API, "読めない道筋"));
    };
    let drive = text.get(..3).is_some_and(|head| head.eq_ignore_ascii_case(b"C:\\"));
    if !drive {
        return Err(unsupported(API, "ドライブ C の根で始まらない道筋"));
    }
    let error = WinError::NOT_CONNECTED;
    win.fail(env, at.thread, error, error.0)
}
