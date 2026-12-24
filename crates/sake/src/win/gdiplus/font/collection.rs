//! GDI+ の書体の族 (GpFontFamily) と族の集まり (GpFontCollection) の関数。
//!
//! 測った出力は guest/gdipfam.golden (このゲストが持つ書体) と guest/gdiplist.golden (機械の書体)。最後のエラーを変えるのは、機械の書体の集まりを初めて使う関数、
//! ファイルの書体を加える関数 ([`super::add`])、その族を初めて使う関数だけ (どれも 0 にする)。

use crate::end::End;
use crate::guest::{Va, le_bytes};
use crate::win::Reply;
use crate::win::api::{Api, TRUE, api, unsupported};
use crate::win::args::{DataLength, Flags, GpCollection, GpFamily, LocaleNumber};
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::env::abi::{self, Guest};
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::font::cells::Cells;
use crate::win::gdiplus::font::family::{Collection, Family, borrow_family, drop_collection, family_count, find_family, installed_collection, listed_families, machine_family, machine_of, return_family, use_cells};
use crate::win::gdiplus::objects;
use crate::win::gdiplus::status::Status;

/// 族と集まりの関数。
pub static APIS: [Api; 17] = [
    api!(Gdiplus, "GdipCloneFontFamily", typed clone_font_family),
    api!(Gdiplus, "GdipCreateFontFamilyFromName", typed create_font_family_from_name),
    api!(Gdiplus, "GdipDeleteFontFamily", typed delete_font_family),
    api!(Gdiplus, "GdipDeletePrivateFontCollection", typed delete_private_font_collection),
    api!(Gdiplus, "GdipGetCellAscent", typed get_cell_ascent),
    api!(Gdiplus, "GdipGetCellDescent", typed get_cell_descent),
    api!(Gdiplus, "GdipGetEmHeight", typed get_em_height),
    api!(Gdiplus, "GdipGetFamilyName", typed get_family_name),
    api!(Gdiplus, "GdipGetFontCollectionFamilyCount", typed get_font_collection_family_count),
    api!(Gdiplus, "GdipGetFontCollectionFamilyList", typed get_font_collection_family_list),
    api!(Gdiplus, "GdipGetGenericFontFamilyMonospace", typed get_generic_font_family_monospace),
    api!(Gdiplus, "GdipGetGenericFontFamilySansSerif", typed get_generic_font_family_sans_serif),
    api!(Gdiplus, "GdipGetGenericFontFamilySerif", typed get_generic_font_family_serif),
    api!(Gdiplus, "GdipGetLineSpacing", typed get_line_spacing),
    api!(Gdiplus, "GdipIsStyleAvailable", typed is_style_available),
    api!(Gdiplus, "GdipNewInstalledFontCollection", typed new_installed_font_collection),
    api!(Gdiplus, "GdipNewPrivateFontCollection", typed new_private_font_collection),
];

/// GdipGetFamilyName の書く単位の最大 (NUL を除く)。
const LONGEST_NAME: usize = 31;
/// 族を探す名前として読む単位の最大。
const MOST_NAME: usize = 0x1_0000;

/// 32 ビットの値 `value` (ポインタか数) を `out` へ書く。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 書いて Ok。書けなければ access violation @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 値はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, u32, Va) -> Result<Reply, End>)]
pub(super) fn give_handle(ctx: &mut Ctx<'_, '_, Gdiplus>, value: u32, out: Va) -> Result<Reply, End> {
    Ok(ctx.write_or_raise(out, &value.to_le_bytes())?.err().unwrap_or(Status::Ok.reply()))
}

/// 族の寸法についての答え `ask` を `out` へ書く。
///
/// # 契約
/// - 拒む: [`use_cells`] の拒むもの
/// - 後: 族か `out` が NULL なら InvalidParameter、他は答えを書いて Ok。書けなければ access violation @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Va), fn(Cells) -> [u8; N]) -> Result<Reply, End>)]
fn tell_cells<const N: usize>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (family, out): (u32, Va), ask: fn(Cells) -> [u8; N]) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    match use_cells(ctx, api, family)? {
        Ok(cells) => Ok(ctx.write_or_raise(out, &ask(cells))?.err().unwrap_or(Status::Ok.reply())),
        Err(status) => Ok(status.reply()),
    }
}

/// 共通の族 (サンセリフ・セリフ・等幅の番号から `which` が選ぶ) のポインタを `out` へ書く。
///
/// # 契約
/// - 拒む: [`installed_collection`] と [`machine_family`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、`out` が NULL なら InvalidParameter、他はポインタを書いて Ok @test(sake::guests gdiplist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 族のポインタを作った後か、書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, fn([usize; 3]) -> usize, Va) -> Result<Reply, End>)]
fn shared_family(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, which: fn([usize; 3]) -> usize, out: Va) -> Result<Reply, End> {
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    installed_collection(ctx, api)?;
    let index = which(machine_of(ctx).shared);
    let family = machine_family(ctx, api, index)?;
    give_handle(ctx, family, out)
}

/// `GdipCloneFontFamily(族, 出力先)`。
///
/// # 契約
/// - 拒む: [`borrow_family`] の拒むもの
/// - 後: 族か出力先が NULL なら InvalidParameter、他は族の借りを一つ増やし、同じポインタを書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFamily, Va)) -> Result<Reply, End>)]
fn clone_font_family(ctx: &mut Ctx<'_, '_, Gdiplus>, (family, out): (GpFamily, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCloneFontFamily";
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    match borrow_family(ctx, API, family.0)? {
        Ok(()) => give_handle(ctx, family.0, out),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipCreateFontFamilyFromName(名前, 集まり, 出力先)`。
///
/// # 契約
/// - 拒む: [`find_family`] と [`installed_collection`] と [`objects::held_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、名前か出力先が NULL なら InvalidParameter で出力先に触れない。集まり (NULL なら機械の書体) にどれかの言語の名前の同じ族があればポインタを書いて Ok、無ければ NULL を書いて FontFamilyNotFound @test(sake::guests gdipfam::the_default_host_matches_windows) @test(sake::guests gdiplist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 族のポインタを作った後か、書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, GpCollection, Va)) -> Result<Reply, End>)]
fn create_font_family_from_name(ctx: &mut Ctx<'_, '_, Gdiplus>, (name, collection, out): (Va, GpCollection, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateFontFamilyFromName";
    if let Some(status) = objects::refused_pointers(ctx, &[out, name]) {
        return Ok(status.reply());
    }
    let read = abi::read_wide(ctx.process(), ctx.env(), name, MOST_NAME).or_fault()?;
    let name = match ctx.or_raise(read) {
        Ok(name) => name.ok_or(unsupported(API, GdiplusCase::UnlistedFont))?,
        Err(reply) => return Ok(reply),
    };
    let collection = if collection.0 == 0 { installed_collection(ctx, API)? } else { collection.0 };
    let Ok(held) = objects::held_object::<Collection>(ctx, API, collection)? else { return Ok(Status::InvalidParameter.reply()) };
    match find_family(ctx, API, &held, name.units())? {
        Some(family) => give_handle(ctx, family, out),
        None => objects::give_nothing(ctx, Status::FontFamilyNotFound, out),
    }
}

/// `GdipDeleteFontFamily(族)`。
///
/// # 契約
/// - 拒む: [`return_family`] の拒むもの
/// - 後: 族が NULL なら InvalidParameter、他は借りを一つ減らして Ok @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`return_family`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFamily,)) -> Result<Reply, End>)]
fn delete_font_family(ctx: &mut Ctx<'_, '_, Gdiplus>, (family,): (GpFamily,)) -> Result<Reply, End> {
    Ok(return_family(ctx, "GdipDeleteFontFamily", family.0)?.err().unwrap_or(Status::Ok).reply())
}

/// `GdipDeletePrivateFontCollection(集まりのポインタの番地)`。
///
/// # 契約
/// - 拒む: [`drop_collection`] の拒むもの
/// - 後: 番地が NULL なら InvalidParameter。他は、そこにある集まり (NULL ならどれも) を消し、NULL を書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 集まりを消した後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
fn delete_private_font_collection(ctx: &mut Ctx<'_, '_, Gdiplus>, (held,): (Va,)) -> Result<Reply, End> {
    if held.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let collection = match ctx.read_or_raise::<u32>(held)? {
        Ok(collection) => collection,
        Err(reply) => return Ok(reply),
    };
    drop_collection(ctx, "GdipDeletePrivateFontCollection", collection)?;
    objects::give_nothing(ctx, Status::Ok, held)
}

/// `GdipGetCellAscent(族, 書式, 出力先)`。
///
/// # 契約
/// - 拒む: [`use_cells`] の拒むもの
/// - 後: 族か出力先が NULL なら InvalidParameter、他は書式によらない上の高さ (16 ビット) を書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFamily, Flags, Va)) -> Result<Reply, End>)]
fn get_cell_ascent(ctx: &mut Ctx<'_, '_, Gdiplus>, (family, _style, out): (GpFamily, Flags, Va)) -> Result<Reply, End> {
    tell_cells(ctx, "GdipGetCellAscent", (family.0, out), |cells| cells.ascent.to_le_bytes())
}

/// `GdipGetCellDescent(族, 書式, 出力先)`。
///
/// # 契約
/// - 拒む: [`use_cells`] の拒むもの
/// - 後: 族か出力先が NULL なら InvalidParameter、他は書式によらない下の深さ (16 ビット) を書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFamily, Flags, Va)) -> Result<Reply, End>)]
fn get_cell_descent(ctx: &mut Ctx<'_, '_, Gdiplus>, (family, _style, out): (GpFamily, Flags, Va)) -> Result<Reply, End> {
    tell_cells(ctx, "GdipGetCellDescent", (family.0, out), |cells| cells.descent.to_le_bytes())
}

/// `GdipGetEmHeight(族, 書式, 出力先)`。
///
/// # 契約
/// - 拒む: [`use_cells`] の拒むもの
/// - 後: 族か出力先が NULL なら InvalidParameter、他は書式によらないem (16 ビット) を書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFamily, Flags, Va)) -> Result<Reply, End>)]
fn get_em_height(ctx: &mut Ctx<'_, '_, Gdiplus>, (family, _style, out): (GpFamily, Flags, Va)) -> Result<Reply, End> {
    tell_cells(ctx, "GdipGetEmHeight", (family.0, out), |cells| cells.em.to_le_bytes())
}

/// `GdipGetFamilyName(族, 出力先, 言語)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、測っていない言語の名前なら `UnmeasuredNameLanguage` の `End`
/// - 後: 族が NULL なら InvalidParameter、出力先が NULL なら Ok。他は言語 (下の 16 ビット) の名前を 31 単位まで NUL 終わりで書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows) @test(sake::guests gdiplist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFamily, Va, LocaleNumber)) -> Result<Reply, End>)]
fn get_family_name(ctx: &mut Ctx<'_, '_, Gdiplus>, (family, out, language): (GpFamily, Va, LocaleNumber)) -> Result<Reply, End> {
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
    Ok(ctx.write_or_raise(out, &le_bytes(&units))?.err().unwrap_or(Status::Ok.reply()))
}

/// `GdipGetFontCollectionFamilyCount(集まり, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_for_output`] と [`family_count`] の拒むもの
/// - 後: 集まりか出力先が NULL なら InvalidParameter、他は族の数を書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows) @test(sake::guests gdiplist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCollection, Va)) -> Result<Reply, End>)]
fn get_font_collection_family_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (collection, out): (GpCollection, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCollection, DataLength, Va, Va)) -> Result<Reply, End>)]
fn get_font_collection_family_list(ctx: &mut Ctx<'_, '_, Gdiplus>, (collection, sought, list, found): (GpCollection, DataLength, Va, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
fn get_generic_font_family_monospace(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
    shared_family(ctx, "GdipGetGenericFontFamilyMonospace", |[_, _, index]| index, out)
}

/// `GdipGetGenericFontFamilySansSerif(出力先)`。
///
/// # 契約
/// - 拒む: [`shared_family`] の拒むもの
/// - 後: 出力先が NULL なら InvalidParameter、他はサンセリフの共通の族のポインタを書いて Ok @test(sake::guests gdiplist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
fn get_generic_font_family_sans_serif(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
    shared_family(ctx, "GdipGetGenericFontFamilySansSerif", |[index, _, _]| index, out)
}

/// `GdipGetGenericFontFamilySerif(出力先)`。
///
/// # 契約
/// - 拒む: [`shared_family`] の拒むもの
/// - 後: 出力先が NULL なら InvalidParameter、他はセリフの共通の族のポインタを書いて Ok @test(sake::guests gdiplist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
fn get_generic_font_family_serif(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
    shared_family(ctx, "GdipGetGenericFontFamilySerif", |[_, index, _]| index, out)
}

/// `GdipGetLineSpacing(族, 書式, 出力先)`。
///
/// # 契約
/// - 拒む: [`use_cells`] の拒むもの
/// - 後: 族か出力先が NULL なら InvalidParameter、他は書式によらない行の高さ (16 ビット) を書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFamily, Flags, Va)) -> Result<Reply, End>)]
fn get_line_spacing(ctx: &mut Ctx<'_, '_, Gdiplus>, (family, _style, out): (GpFamily, Flags, Va)) -> Result<Reply, End> {
    tell_cells(ctx, "GdipGetLineSpacing", (family.0, out), |cells| cells.line.to_le_bytes())
}

/// `GdipIsStyleAvailable(族, 書式, 出力先)`。
///
/// # 契約
/// - 拒む: [`use_cells`] の拒むもの
/// - 後: 族か出力先が NULL なら InvalidParameter、他は、無い書式も作って描くので、いつも TRUE を書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFamily, Flags, Va)) -> Result<Reply, End>)]
fn is_style_available(ctx: &mut Ctx<'_, '_, Gdiplus>, (family, _style, out): (GpFamily, Flags, Va)) -> Result<Reply, End> {
    tell_cells(ctx, "GdipIsStyleAvailable", (family.0, out), |_| TRUE.to_le_bytes())
}

/// `GdipNewInstalledFontCollection(出力先)`。
///
/// # 契約
/// - 拒む: [`installed_collection`] の拒むもの
/// - 後: 出力先が NULL なら InvalidParameter、他は機械の書体の集まりの、いつも同じポインタを書いて Ok @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
fn new_installed_font_collection(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
fn new_private_font_collection(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
    match objects::refused_output(ctx, out) {
        Some(status) => Ok(status.reply()),
        None => objects::give_object(ctx, "GdipNewPrivateFontCollection", Collection::default(), out),
    }
}
