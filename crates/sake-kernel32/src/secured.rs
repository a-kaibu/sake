//! ファイルとフォルダーの DACL が操作を許すことを確かめる。

use sake::end::End;
use sake_winfiles::changing::rules::permits;
use sake::host::FoldedPath;
use sake::win::ctx::Ctx;
use sake::win::api::unsupported;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::cases::Kernel32Case;

pub(super) use sake_winfiles::changing::rules::Doing;

/// DACL が `path` に対する操作 `doing` を許すことを確かめる ([`sake_winfiles::changing::rules::permits`])。
///
/// # 契約
/// - 拒む: DACL が操作を許さないときの答えは測っていないので `Unsupported`。判定や受け継ぐ中身を測っていない DACL も同じ
/// - 後: ゲストが DACL を置いていない対象は、いつも許す
pub(super) fn require(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, path: &FoldedPath, doing: Doing) -> Result<(), End> {
    if permits(&ctx.core().files, ctx.core().start.elevated, path, doing) { Ok(()) } else { Err(unsupported(api, Kernel32Case::UnmeasuredSecurity)) }
}
