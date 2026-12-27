//! 書体の家族の寸法と名前と、一覧を尋ねる関数。

use super::*;

/// `GdipGetCellAscent(族, 書式, 出力先)`。
///
/// # 契約
/// - 拒む: [`use_cells`] の拒むもの
/// - 後: 族か出力先が NULL なら InvalidParameter、他は書式によらない上の高さ (16 ビット) を書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFamily, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn get_cell_ascent(ctx: &mut Ctx<'_, '_, Gdiplus>, (family, _style, out): (GpFamily, Flags, Va)) -> Result<Reply, End> {
    tell_cells(ctx, "GdipGetCellAscent", (family.0, out), |cells| cells.ascent.to_le_bytes())
}

/// `GdipGetCellDescent(族, 書式, 出力先)`。
///
/// # 契約
/// - 拒む: [`use_cells`] の拒むもの
/// - 後: 族か出力先が NULL なら InvalidParameter、他は書式によらない下の深さ (16 ビット) を書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFamily, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn get_cell_descent(ctx: &mut Ctx<'_, '_, Gdiplus>, (family, _style, out): (GpFamily, Flags, Va)) -> Result<Reply, End> {
    tell_cells(ctx, "GdipGetCellDescent", (family.0, out), |cells| cells.descent.to_le_bytes())
}

/// `GdipGetEmHeight(族, 書式, 出力先)`。
///
/// # 契約
/// - 拒む: [`use_cells`] の拒むもの
/// - 後: 族か出力先が NULL なら InvalidParameter、他は書式によらないem (16 ビット) を書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFamily, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn get_em_height(ctx: &mut Ctx<'_, '_, Gdiplus>, (family, _style, out): (GpFamily, Flags, Va)) -> Result<Reply, End> {
    tell_cells(ctx, "GdipGetEmHeight", (family.0, out), |cells| cells.em.to_le_bytes())
}

/// `GdipGetFamilyName(族, 出力先, 言語)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、測っていない言語の名前なら `UnmeasuredNameLanguage` の `End`
/// - 後: 族が NULL なら InvalidParameter、出力先が NULL なら Ok。他は言語 (下の 16 ビット) の名前を 31 単位まで NUL 終わりで書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows) @test(sake::guests gdiplist::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFamily, Va, LocaleNumber)) -> Result<Reply, End>)]
pub(super) fn get_family_name(ctx: &mut Ctx<'_, '_, Gdiplus>, (family, out, language): (GpFamily, Va, LocaleNumber)) -> Result<Reply, End> {
    const API: &str = "GdipGetFamilyName";
    let family = match objects::held_object::<Family>(ctx, API, family.0)? {
        Ok(family) => family,
        Err(status) => return Ok(status.reply()),
    };
    if out.get() == 0 {
        return Ok(Status::Ok.reply());
    }
    let [first, second, _, _] = language.0.to_le_bytes();
    let name = family.called(u16::from_le_bytes([first, second])).ok_or(unsupported(API, GdiplusCase::UnmeasuredNameLanguage))?;
    let mut units: Vec<u16> = name.iter().take(LONGEST_NAME).copied().collect();
    units.push(0);
    Ok(Reply::after(ctx.write_or_raise(out, &le_bytes(&units))?, Status::Ok.reply()))
}

/// `GdipGetFontCollectionFamilyCount(集まり, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_for_output`] と [`family_count`] の拒むもの
/// - 後: 集まりか出力先が NULL なら InvalidParameter、他は族の数を書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows) @test(sake::guests gdiplist::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCollection, Va)) -> Result<Reply, End>)]
pub(super) fn get_font_collection_family_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (collection, out): (GpCollection, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetFontCollectionFamilyCount";
    let collection = match objects::held_for_output::<Collection>(ctx, API, collection.0, out)? {
        Ok(collection) => collection,
        Err(status) => return Ok(status.reply()),
    };
    let count = u32::try_from(family_count(ctx, &collection)).map_err(|_| unsupported(API, GdiplusCase::ObjectsRunOut))?;
    give_handle(ctx, count, out)
}

/// `GdipGetFontCollectionFamilyList(集まり, 求める数, 並び, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_for_output`] と [`listed_families`] の拒むもの
/// - 後: 集まりか並びか出力先が NULL なら InvalidParameter。他は大文字にした名前の順の族のポインタを、求める数まで並びに書き、書いた数を出力先に書いて Ok。求める数が負なら 0 個 @test(sake::guests gdipfam::the_default_host_matches_windows) @test(sake::guests gdiplist::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 並びを書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCollection, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_font_collection_family_list(ctx: &mut Ctx<'_, '_, Gdiplus>, (collection, sought, list, found): (GpCollection, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetFontCollectionFamilyList";
    if list.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let collection = match objects::held_for_output::<Collection>(ctx, API, collection.0, found)? {
        Ok(collection) => collection,
        Err(status) => return Ok(status.reply()),
    };
    let mut families = listed_families(ctx, API, &collection)?;
    families.truncate(usize::try_from(sought.0.cast_signed().max(0)).map_err(|_| unsupported(API, GdiplusCase::ObjectsRunOut))?);
    if let Err(reply) = ctx.write_or_raise(list, &le_bytes(&families))? {
        return Ok(reply);
    }
    let count = u32::try_from(families.len()).map_err(|_| unsupported(API, GdiplusCase::ObjectsRunOut))?;
    give_handle(ctx, count, found)
}

/// `GdipGetGenericFontFamilyMonospace(出力先)`。
///
/// # 契約
/// - 拒む: [`shared_family`] の拒むもの
/// - 後: 出力先が NULL なら InvalidParameter、他は等幅の共通の族のポインタを書いて Ok @test(sake::guests gdiplist::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
pub(super) fn get_generic_font_family_monospace(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
    shared_family(ctx, "GdipGetGenericFontFamilyMonospace", |[_, _, index]| index, out)
}

/// `GdipGetGenericFontFamilySansSerif(出力先)`。
///
/// # 契約
/// - 拒む: [`shared_family`] の拒むもの
/// - 後: 出力先が NULL なら InvalidParameter、他はサンセリフの共通の族のポインタを書いて Ok @test(sake::guests gdiplist::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
pub(super) fn get_generic_font_family_sans_serif(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
    shared_family(ctx, "GdipGetGenericFontFamilySansSerif", |[index, _, _]| index, out)
}

/// `GdipGetGenericFontFamilySerif(出力先)`。
///
/// # 契約
/// - 拒む: [`shared_family`] の拒むもの
/// - 後: 出力先が NULL なら InvalidParameter、他はセリフの共通の族のポインタを書いて Ok @test(sake::guests gdiplist::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
pub(super) fn get_generic_font_family_serif(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
    shared_family(ctx, "GdipGetGenericFontFamilySerif", |[_, index, _]| index, out)
}

/// `GdipGetLineSpacing(族, 書式, 出力先)`。
///
/// # 契約
/// - 拒む: [`use_cells`] の拒むもの
/// - 後: 族か出力先が NULL なら InvalidParameter、他は書式によらない行の高さ (16 ビット) を書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFamily, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn get_line_spacing(ctx: &mut Ctx<'_, '_, Gdiplus>, (family, _style, out): (GpFamily, Flags, Va)) -> Result<Reply, End> {
    tell_cells(ctx, "GdipGetLineSpacing", (family.0, out), |cells| cells.line.to_le_bytes())
}

/// `GdipIsStyleAvailable(族, 書式, 出力先)`。
///
/// # 契約
/// - 拒む: [`use_cells`] の拒むもの
/// - 後: 族か出力先が NULL なら InvalidParameter、他は、無い書式も作って描くので、いつも TRUE を書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFamily, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn is_style_available(ctx: &mut Ctx<'_, '_, Gdiplus>, (family, _style, out): (GpFamily, Flags, Va)) -> Result<Reply, End> {
    tell_cells(ctx, "GdipIsStyleAvailable", (family.0, out), |_| TRUE.to_le_bytes())
}

/// `GdipNewInstalledFontCollection(出力先)`。
///
/// # 契約
/// - 拒む: [`installed_collection`] の拒むもの
/// - 後: 出力先が NULL なら InvalidParameter、他は機械の書体の集まりの、いつも同じポインタを書いて Ok @test(sake::guests gdipfont::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
pub(super) fn new_installed_font_collection(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    let handle = installed_collection(ctx, "GdipNewInstalledFontCollection")?;
    give_handle(ctx, handle, out)
}

/// `GdipNewPrivateFontCollection(出力先)`。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter。他は族の無い集まりのポインタを書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
pub(super) fn new_private_font_collection(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
    match objects::refused_output(ctx, out) {
        Some(status) => Ok(status.reply()),
        None => objects::give_object(ctx, "GdipNewPrivateFontCollection", Collection::default(), out),
    }
}
