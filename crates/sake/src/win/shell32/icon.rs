//! ファイルのアイコンを取り出す (shell32 の `ExtractIconA`)。
//!
//! Windows 実機 (guest/dxutwin.golden の icon): 実行ファイル自身のパスと番号 0 では、最初のアイコンの組から共有でないアイコンを作って
//! 返し、最後のエラーは ERROR_RESOURCE_ENUM_USER_STOP (資源の列挙を番号の所で止める)。

use crate::win::args::{Hinstance, Index};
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

#[cfg(kani)]
mod proofs;

/// アイコンを取り出す関数。
pub static APIS: [Api; 1] = [
    api!(Shell32, "ExtractIconA", typed extract_icon_a),
];

/// MAX_PATH。
const MAX_PATH: usize = 260;

/// 番号 `index` で、実行ファイル自身 (`own`) か他のファイルを問う呼び出しに答えられるか。
///
/// # 契約
/// - 拒む: 0 でない番号は `ExtractIconIndex`、他のファイルは `ExtractIconFile`
/// - 後: 実行ファイル自身の番号 0 だけを受ける @kani(shell_extracts_own_first_icon)
///
/// 篩型で絞らない: 番号はどの値でも (分けるだけ)
#[flux_rs::spec(fn(u32, bool) -> Result<(), Shell32Case>)]
const fn extractable(index: u32, own: bool) -> Result<(), Shell32Case> {
    match (index, own) {
        (0, true) => Ok(()),
        (0, false) => Err(Shell32Case::ExtractIconFile),
        (_, _) => Err(Shell32Case::ExtractIconIndex),
    }
}

/// ExtractIconA。`instance` は使わない。
///
/// # 契約
/// - 拒む: 0 でない番号、読めないか長すぎる名前、実行ファイルのパス (大文字と小文字を区別しない) でない名前、アイコンの組の無い実行ファイル、尽きたハンドルは `Unsupported`
/// - 後: 最初のアイコンの組の新しいアイコンを返し、最後のエラーを ERROR_RESOURCE_ENUM_USER_STOP にする @test(sake::guests dxutwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hinstance, Va, Index)) -> Result<Reply, End>)]
fn extract_icon_a(ctx: &mut Ctx<'_, '_, Shell32>, (_instance, file, index): (Hinstance, Va, Index)) -> Result<Reply, End> {
    const API: &str = "ExtractIconA";
    let unreadable = unsupported(API, Shell32Case::UnreadableIconFile);
    let name = abi::read_name(ctx.process(), ctx.env(), file, MAX_PATH, unreadable).or_fault()?.map_err(|_| unsupported(API, Shell32Case::UnreadableIconFile))?;
    let own = needs::exe_path(ctx).is_some_and(|path| path.eq_ignore_ascii_case(&name));
    extractable(index.0, own).map_err(|case| unsupported(API, case))?;
    let icon = needs::first_icon(ctx).map_err(|case| unsupported(API, case))?;
    ctx.fail(WinError::RESOURCE_ENUM_USER_STOP, icon)
}
