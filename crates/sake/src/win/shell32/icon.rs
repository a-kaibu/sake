//! ファイルのアイコンを取り出す (shell32 の `ExtractIconA`)。
//!
//! Windows 実機 (guest/dxutwin.golden の icon): 実行ファイル自身のパスと番号 0 では、最初のアイコンの組から共有でないアイコンを作って
//! 返し、最後のエラーは ERROR_RESOURCE_ENUM_USER_STOP (資源の列挙を番号の所で止める)。

use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Shell32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::shell32::Shell32;
use crate::win::Reply;

use super::needs;

/// アイコンを取り出す関数。
pub static APIS: [Api; 1] = [
    api!(Shell32, "ExtractIconA", extract_icon_a),
];

/// MAX_PATH。
const MAX_PATH: usize = 260;

/// ExtractIconA。`instance` は使わない。
///
/// # 契約
/// - 拒む: 0 でない番号、読めないか長すぎる名前、実行ファイルのパス (大文字と小文字を区別しない) でない名前、アイコンの組の無い実行ファイル、尽きたハンドルは `Unsupported`
/// - 後: 最初のアイコンの組の新しいアイコンを返し、最後のエラーを ERROR_RESOURCE_ENUM_USER_STOP にする @test(sake::guests dxutwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn extract_icon_a(ctx: &mut Ctx<'_, '_, Shell32>, (_instance, file, index): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ExtractIconA";
    if index != 0 {
        return Err(unsupported(API, Shell32Case::ExtractIconIndex));
    }
    let unreadable = unsupported(API, Shell32Case::UnreadableIconFile);
    let name = abi::read_name(ctx.process(), ctx.env(), Va::new(file), MAX_PATH, unreadable).or_fault()?.map_err(|_| unsupported(API, Shell32Case::UnreadableIconFile))?;
    if !needs::exe_path(ctx).is_some_and(|path| path.eq_ignore_ascii_case(&name)) {
        return Err(unsupported(API, Shell32Case::ExtractIconFile));
    }
    let icon = needs::first_icon(ctx).map_err(|case| unsupported(API, case))?;
    ctx.fail(WinError::RESOURCE_ENUM_USER_STOP, icon)
}
