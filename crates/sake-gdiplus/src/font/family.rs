//! 実行の文脈を持つ関数 (文字、LOGFONT、書体の追加) から、族と集まりの表 ([`sake_gdiplus_core::font::tables`]) を使う所。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::api::unsupported;
use sake::win::step::ended;
use sake_font::sysface::{Face, FontFile};
use sake_gdiplus_core::font::family::Given;
use sake_gdiplus_rules::font::cells::Cells;
use sake_num::{Absent, OrAbsent as _};

pub(crate) use sake_gdiplus_core::font::family::{Collection, Family};
use sake_gdiplus_core::font::machine::Machine;

use crate::Gdiplus;
use crate::cases::GdiplusCase;
use crate::needs;
use crate::status::Status;

/// この機械の書体の表。
pub(super) const fn machine_of(ctx: &Ctx<'_, '_, Gdiplus>) -> &'static Machine {
    Machine::of(ctx.core().code_page)
}

/// 機械の書体の集まりのポインタ ([`sake_gdiplus_core::font::tables::Tables::installed_collection`])。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut` の `End`
/// - 後: いつも同じポインタ @test(sake::guests gdipfont::the_default_host_matches_windows)
pub(super) fn installed_collection(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str) -> Result<u32, End> {
    let code_page = ctx.core().code_page;
    let (handle, error) = ctx.dll_mut().objects.font_tables(code_page).installed_collection().map_err(|halt| ended(api, halt))?;
    if let Some(error) = error {
        ctx.set_last_error(error)?;
    }
    Ok(handle)
}

/// 機械の族 `index` のポインタ ([`sake_gdiplus_core::font::tables::Tables::machine_family`])。
///
/// # 契約
/// - 拒む: 表に無い番号なら `UnlistedFont` の `End`
/// - 後: 同じ族ならいつも同じポインタ @test(sake::guests gdipfont::the_default_host_matches_windows)
pub(super) fn machine_family(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, index: usize) -> Result<u32, End> {
    let code_page = ctx.core().code_page;
    ctx.dll_mut().objects.font_tables(code_page).machine_family(index).map_err(|halt| ended(api, halt))
}

/// 族 `handle` の寸法 ([`sake_gdiplus_core::font::tables::Tables::use_cells`])。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject` の `End`
/// - 後: NULL なら InvalidParameter、他は族の寸法 @test(sake::guests gdipfam::the_default_host_matches_windows)
pub(crate) fn use_cells(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<Cells, Status>, End> {
    let code_page = ctx.core().code_page;
    let used = ctx.dll_mut().objects.font_tables(code_page).use_cells(handle).map_err(|halt| ended(api, halt))?;
    let (cells, error) = match used {
        Ok(used) => used,
        Err(status) => return Ok(Err(status)),
    };
    if let Some(error) = error {
        ctx.set_last_error(error)?;
    }
    Ok(Ok(cells))
}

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

/// 族 `handle` の書体のファイルと面。
///
/// # 契約
/// - 拒む: 族が無ければ `UnknownObject`、面を読み込んでいない機械の族なら `UnloadedFace` の `End`
/// - 後: 渡した書体の族は加えた面、機械の族は機械の書体のファイルの同じ英語の名前の面 @test(sake::guests gdipmeas::the_default_host_matches_windows)
pub(crate) fn face_in<'a>(ctx: &'a Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<(&'a FontFile, &'a Face), End> {
    let found = match ctx.dll().objects.family(handle).ok_or(unsupported(api, GdiplusCase::UnknownObject))? {
        Family::Given(Given { font, index, .. }) => font.faces.get(*index).map(|face| (&**font, face)),
        Family::Machine(listed) => needs::system_face(ctx, listed.names.first().map(|name| name.units).absent_default(Absent::Empty)),
    };
    found.ok_or(unsupported(api, GdiplusCase::UnloadedFace))
}
