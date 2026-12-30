//! 実行の文脈を持つ関数 (文字、書体の追加) から、族と集まりの表 ([`sake_gdiplus_core::font::tables`]) を使う所。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::step::ended;

pub(crate) use sake_gdiplus_core::font::family::{Collection, Family};

use crate::Gdiplus;

/// 渡した中身 `bytes` の書体を、集まり `collection` に加える ([`sake_gdiplus_core::font::tables::Tables::add_faces`])。
///
/// # 契約
/// - 拒む: `add_faces` の拒むものなら `End`
/// - 後: 読めた面ごとの族を加えた @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前の面を加えた後で止まる
pub(crate) fn add_faces(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, collection: u32, bytes: &[u8], file: bool) -> Result<(), End> {
    let code_page = ctx.core().code_page;
    ctx.dll_mut().objects.font_tables(code_page).add_faces(collection, bytes, file).map_err(|halt| ended(api, halt))
}
