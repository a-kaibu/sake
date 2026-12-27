//! 手続きをまるごと別のモジュールに渡すコントロール (RICHEDIT と ScrollBar)。

use sake::end::End;
use sake::win::Reply;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;

use super::Kind;
use crate::User;

/// 種類 `kind` のコントロール `hwnd` のメッセージを渡す。
///
/// # 契約
/// - 後: RICHEDIT は richedit、他は ScrollBar の手続き @test(sake::guests richedit::the_default_host_matches_windows) @test(sake::guests scrollmsg::the_default_host_matches_windows)
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, kind: &Kind, (message, wparam, lparam): (u32, u32, u32)) -> Result<Reply, End> {
    if matches!(kind, Kind::RichEdit { .. }) {
        return crate::richedit::message(ctx, hwnd, message, wparam, lparam);
    }
    super::scrollbar::message(ctx, hwnd, (message, wparam, lparam))
}
