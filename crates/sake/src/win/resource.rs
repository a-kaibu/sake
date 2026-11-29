//! 資源の像 (user32 の `LoadImageA`)。
//!
//! 資源のディレクトリ (.rsrc) の無いモジュール (実行ファイルかゲストの DLL) から読もうとすると、
//! Windows と同じく名前を見ずに NULL と ERROR_RESOURCE_DATA_NOT_FOUND を返す (guest/image.golden)。
//! 資源のディレクトリのあるモジュール、系の像 (hinst が NULL)、ファイルからの読み込みは止める。

use super::api::{Api, At, api, unsupported};
use super::error::WinError;
use super::{Env, Reply, Windows};
use crate::end::End;

/// 資源の像の関数。
pub static APIS: [Api; 1] = [
    api!("user32", "LoadImageA", load_image_a, 6),
];

/// IMAGE_BITMAP・IMAGE_ICON・IMAGE_CURSOR の最大 (IMAGE_CURSOR)。
const IMAGE_LAST: u32 = 2;
/// ファイルから読む (LR_LOADFROMFILE)。
const LR_LOADFROMFILE: u32 = 0x0010;

/// モジュールの資源の像を読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: hinst が NULL (系の像)、LR_LOADFROMFILE、IMAGE_BITMAP・IMAGE_ICON・IMAGE_CURSOR 以外の種類、資源のディレクトリのあるモジュール、どのモジュールでもないハンドルは `Unsupported`
/// - 後: 資源のディレクトリの無い実行ファイルとゲストの DLL は、名前に関わらず NULL と ERROR_RESOURCE_DATA_NOT_FOUND @test(sake::image image::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn load_image_a(win: &mut Windows, env: &mut Env<'_>, at: At, [hinst, _name, kind, _cx, _cy, flags]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "LoadImageA";
    if hinst == 0 {
        return Err(unsupported(API, "hinst が NULL の系の像"));
    }
    if flags & LR_LOADFROMFILE != 0 {
        return Err(unsupported(API, "LR_LOADFROMFILE"));
    }
    if kind > IMAGE_LAST {
        return Err(unsupported(API, "IMAGE_BITMAP・IMAGE_ICON・IMAGE_CURSOR 以外の種類"));
    }
    let resources = if hinst == win.image_base {
        win.image_resources
    } else {
        match win.modules.iter().find(|loaded| loaded.base == hinst) {
            Some(loaded) => loaded.resources,
            None => return Err(unsupported(API, "実行ファイルとゲストの DLL でないハンドル")),
        }
    };
    if resources {
        return Err(unsupported(API, "資源のディレクトリのあるモジュールの像"));
    }
    win.fail(env, at.thread, WinError::RESOURCE_DATA_NOT_FOUND, 0)
}
