//! GDI+ の書体の族 (GpFontFamily) と族の集まり (GpFontCollection) の関数。
//!
//! 測った出力は guest/gdipfam.golden (このゲストが持つ書体) と guest/gdiplist.golden (機械の書体)。最後のエラーを変えるのは、機械の書体の集まりを初めて使う関数、
//! ファイルの書体を加える関数 ([`super::add`])、その族を初めて使う関数だけ (どれも 0 にする)。

use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::api::{Api, TRUE, api, unsupported};
use sake::win::args::{DataLength, Flags, GpCollection, GpFamily, LocaleNumber};
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use sake::win::env::abi::{self, Guest};
use crate::Gdiplus;
use sake_gdiplus_rules::font::cells::Cells;
use crate::font::family::{Collection, Family, borrow_family, drop_collection, family_count, find_family, installed_collection, listed_families, machine_family, machine_of, return_family, use_cells};
use crate::objects;
use crate::status::{Answer, Status};

mod queries;

use queries::{get_cell_ascent, get_cell_descent, get_em_height, get_family_name, get_font_collection_family_count, get_font_collection_family_list, get_generic_font_family_monospace, get_generic_font_family_sans_serif, get_generic_font_family_serif, get_line_spacing, is_style_available, new_installed_font_collection, new_private_font_collection};

/// 族と集まりの関数。
pub static APIS: [Api; 17] = [
    api!(Gdiplus, "GdipCloneFontFamily", clone_font_family),
    api!(Gdiplus, "GdipCreateFontFamilyFromName", create_font_family_from_name),
    api!(Gdiplus, "GdipDeleteFontFamily", delete_font_family),
    api!(Gdiplus, "GdipDeletePrivateFontCollection", delete_private_font_collection),
    api!(Gdiplus, "GdipGetCellAscent", get_cell_ascent),
    api!(Gdiplus, "GdipGetCellDescent", get_cell_descent),
    api!(Gdiplus, "GdipGetEmHeight", get_em_height),
    api!(Gdiplus, "GdipGetFamilyName", get_family_name),
    api!(Gdiplus, "GdipGetFontCollectionFamilyCount", get_font_collection_family_count),
    api!(Gdiplus, "GdipGetFontCollectionFamilyList", get_font_collection_family_list),
    api!(Gdiplus, "GdipGetGenericFontFamilyMonospace", get_generic_font_family_monospace),
    api!(Gdiplus, "GdipGetGenericFontFamilySansSerif", get_generic_font_family_sans_serif),
    api!(Gdiplus, "GdipGetGenericFontFamilySerif", get_generic_font_family_serif),
    api!(Gdiplus, "GdipGetLineSpacing", get_line_spacing),
    api!(Gdiplus, "GdipIsStyleAvailable", is_style_available),
    api!(Gdiplus, "GdipNewInstalledFontCollection", new_installed_font_collection),
    api!(Gdiplus, "GdipNewPrivateFontCollection", new_private_font_collection),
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, u32, Va) -> Result<Reply, End>)]
pub(super) fn give_handle(ctx: &mut Ctx<'_, '_, Gdiplus>, value: u32, out: Va) -> Result<Reply, End> {
    Ok(Reply::after(ctx.write_or_raise(out, &value.to_le_bytes())?, Status::Ok.reply()))
}

/// 族の寸法についての答え `ask` を `out` へ書く。
///
/// # 契約
/// - 拒む: [`use_cells`] の拒むもの
/// - 後: 族か `out` が NULL なら InvalidParameter、他は答えを書いて Ok。書けなければ access violation @test(sake::guests gdipfam::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Va), fn(Cells) -> [u8; N]) -> Result<Reply, End>)]
fn tell_cells<const N: usize>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (family, out): (u32, Va), ask: fn(Cells) -> [u8; N]) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    match use_cells(ctx, api, family)? {
        Ok(cells) => Ok(Reply::after(ctx.write_or_raise(out, &ask(cells))?, Status::Ok.reply())),
        Err(status) => Ok(status.reply()),
    }
}

/// 共通の族 (サンセリフ・セリフ・等幅の番号から `which` が選ぶ) のポインタを `out` へ書く。
///
/// # 契約
/// - 拒む: [`installed_collection`] と [`machine_family`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、`out` が NULL なら InvalidParameter、他はポインタを書いて Ok @test(sake::guests gdiplist::the_default_host_matches_windows)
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
/// - 失敗: 変えうる ctx — [`return_family`] と同じ
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFamily,)) -> Result<Reply, End>)]
fn delete_font_family(ctx: &mut Ctx<'_, '_, Gdiplus>, (family,): (GpFamily,)) -> Result<Reply, End> {
    Ok(match return_family(ctx, "GdipDeleteFontFamily", family.0)? {
        Ok(()) => Status::Ok,
        Err(status) => status,
    }
    .reply())
}

/// `GdipDeletePrivateFontCollection(集まりのポインタの番地)`。
///
/// # 契約
/// - 拒む: [`drop_collection`] の拒むもの
/// - 後: 番地が NULL なら InvalidParameter。他は、そこにある集まり (NULL ならどれも) を消し、NULL を書いて Ok @test(sake::guests gdipfam::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 集まりを消した後で止まる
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

