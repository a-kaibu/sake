//! 書体の家族と一覧 (IDWriteFontFamily・IDWriteFontList とその後の版) の方法。

use sake::win::portable::WordOut;
use super::api::{answered, made};
use super::cases::DwriteCase;
use super::collection::{E_FAIL, at, font_made};
use super::fonts::{Look, texts};
use super::held::{family_at, kind_at, referenced};
use super::matching::{Shape, first_match, ranked};
use super::object::{Home, Kind};
use super::fonts::FamilyRow;
use super::text::measured;
use super::Dwrite;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, EnumNumber, Index};
use sake::win::ctx::Ctx;

/// 家族か一覧 `this` の置き場所と書体の並び。
///
/// # 契約
/// - 拒む: 家族でも一覧でもないポインタなら `End`
/// - 後: 家族なら自分と表の全ての書体、一覧なら作った家族と一覧の書体 @test(sake::guests dwobj::the_default_host_matches_windows)
fn listed(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<(Home, Vec<Look>), End> {
    if let Kind::List { home, fonts } = kind_at(ctx, api, this)? {
        return Ok((*home, fonts.clone()));
    }
    let (row, home) = family_at(ctx, api, this)?;
    Ok((home, row.fonts.iter().map(|row| Look { row, added: 0 }).collect()))
}

/// IDWriteFontList::GetFontCollection。
///
/// # 契約
/// - 拒む: 家族でも一覧でもないポインタなら `End`。書けない出力先なら access violation
/// - 後: 持っている集まりの参照を一つ増やして、そのポインタを書いて S_OK @test(sake::guests dwobj::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, WordOut)) -> Result<Reply, End>)]
pub(super) fn get_font_collection(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, WordOut)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontList::GetFontCollection";
    let (home, _) = listed(ctx, API, this.0)?;
    if let Err(reply) = ctx.write_or_raise(out.at(), &out.encoded(0))? {
        return Ok(reply);
    }
    referenced(ctx, API, home.collection)?;
    answered(ctx, out, home.collection)
}

/// IDWriteFontList::GetFontCount。
///
/// # 契約
/// - 拒む: 家族でも一覧でもないポインタなら `End`
/// - 後: 書体の数 @test(sake::guests dwfonts::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_font_count(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    measured(listed(ctx, "IDWriteFontList::GetFontCount", this.0)?.1.len()).map(Reply::Return)
}

/// IDWriteFontList::GetFont。
///
/// # 契約
/// - 拒む: 家族でも一覧でもないポインタなら `End`。書けない出力先なら access violation
/// - 後: まず出力先を NULL にする。並びの中の番号なら新しい書体を書いて S_OK、外なら E_FAIL。最後のエラーは変えない @test(sake::guests dwfonts::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, WordOut)) -> Result<Reply, End>)]
pub(super) fn get_font(ctx: &mut Ctx<'_, '_, Dwrite>, (this, index, out): (ComObject, Index, WordOut)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontList::GetFont";
    let (home, fonts) = listed(ctx, API, this.0)?;
    if let Err(reply) = ctx.write_or_raise(out.at(), &out.encoded(0))? {
        return Ok(reply);
    }
    let Some(look) = at(&fonts, index.0) else { return Ok(Reply::Return(E_FAIL)) };
    font_made(ctx, API, out, (home, *look))
}

/// IDWriteFontFamily::GetFamilyNames。
///
/// # 契約
/// - 拒む: 家族でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 地域ごとの名前の新しい文字列を書いて S_OK。最後のエラーは変えない @test(sake::guests dwfonts::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, WordOut)) -> Result<Reply, End>)]
pub(super) fn get_family_names(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, WordOut)) -> Result<Reply, End> {
    let (row, _) = family_at(ctx, "IDWriteFontFamily::GetFamilyNames", this.0)?;
    if let Err(reply) = ctx.write_or_raise(out.at(), &out.encoded(0))? {
        return Ok(reply);
    }
    made(ctx, out, Kind::Strings(texts(row.names)))
}

/// 合う書体を選ぶ方法。家族を確かめて出力先を NULL にし、家族の表の行と持ち主と頼まれた形を `then` に渡す。
///
/// # 契約
/// - 拒む: 家族でないポインタなら `End`
/// - 後: 出力先が NULL になってから `then` の答え。書けなければ access violation の答え @test(sake::guests dwmatch::the_default_host_matches_windows)
fn matching(
    ctx: &mut Ctx<'_, '_, Dwrite>,
    api: &'static str,
    (this, weight, stretch, style, out): (ComObject, EnumNumber, EnumNumber, EnumNumber, WordOut),
    then: impl FnOnce(&mut Ctx<'_, '_, Dwrite>, (&'static FamilyRow, Home, Shape)) -> Result<Reply, End>,
) -> Result<Reply, End> {
    let (row, home) = family_at(ctx, api, this.0)?;
    let wanted = Shape { weight: weight.0.cast_signed(), stretch: stretch.0.cast_signed(), style: style.0.cast_signed() };
    match ctx.write_or_raise(out.at(), &out.encoded(0))? {
        Ok(()) => then(ctx, (row, home, wanted)),
        Err(reply) => Ok(reply),
    }
}

/// IDWriteFontFamily::GetFirstMatchingFont。
///
/// # 契約
/// - 拒む: 家族でないポインタか、書体の無い家族なら `End`。書けない出力先なら access violation
/// - 後: 頼まれた形に最も合う書体 ([`first_match`]) を書いて S_OK。最後のエラーは変えない @test(sake::guests dwfont::the_default_host_matches_windows) @test(sake::guests dwmatch::the_default_host_matches_windows) @test(sake::guests dwbold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber, EnumNumber, EnumNumber, WordOut)) -> Result<Reply, End>)]
pub(super) fn get_first_matching_font(ctx: &mut Ctx<'_, '_, Dwrite>, (this, weight, stretch, style, out): (ComObject, EnumNumber, EnumNumber, EnumNumber, WordOut)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFamily::GetFirstMatchingFont";
    matching(ctx, API, (this, weight, stretch, style, out), |ctx, (row, home, wanted)| {
        let look = first_match(row, wanted).ok_or(unsupported(API, DwriteCase::EmptyFamily))?;
        font_made(ctx, API, out, (home, look))
    })
}

/// IDWriteFontFamily::GetMatchingFonts。
///
/// # 契約
/// - 拒む: 家族でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 頼まれた形に合う順 ([`ranked`]) の書体の、新しい一覧を書いて S_OK。最後のエラーは変えない @test(sake::guests dwfont::the_default_host_matches_windows) @test(sake::guests dwmatch::the_default_host_matches_windows) @test(sake::guests dwbold::the_default_host_matches_windows) @test(sake::guests dwsim::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber, EnumNumber, EnumNumber, WordOut)) -> Result<Reply, End>)]
pub(super) fn get_matching_fonts(ctx: &mut Ctx<'_, '_, Dwrite>, (this, weight, stretch, style, out): (ComObject, EnumNumber, EnumNumber, EnumNumber, WordOut)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFamily::GetMatchingFonts";
    matching(ctx, API, (this, weight, stretch, style, out), |ctx, (row, home, wanted)| {
        referenced(ctx, API, home.collection)?;
        referenced(ctx, API, home.family)?;
        made(ctx, out, Kind::List { home, fonts: ranked(row.real, wanted) })
    })
}
