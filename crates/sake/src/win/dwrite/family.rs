//! 書体の家族と一覧 (IDWriteFontFamily・IDWriteFontList とその後の版) の方法。

use super::api::{answered, made};
use super::cases::DwriteCase;
use super::collection::{E_FAIL, at, font_made};
use super::fonts::{Look, texts};
use super::held::{family_at, kind_at, referenced};
use super::matching::{Shape, first_match, ranked};
use super::object::{Home, Kind};
use super::text::measured;
use super::Dwrite;
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::args::{ComObject, EnumNumber, Index};
use crate::win::ctx::Ctx;

/// 家族か一覧 `this` の置き場所と書体の並び。
///
/// # 契約
/// - 拒む: 家族でも一覧でもないポインタなら `End`
/// - 後: 家族なら自分と表の全ての書体、一覧なら作った家族と一覧の書体 @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_font_collection(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontList::GetFontCollection";
    let (home, _) = listed(ctx, API, this.0)?;
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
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
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_font_count(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    measured(listed(ctx, "IDWriteFontList::GetFontCount", this.0)?.1.len()).map(Reply::Return)
}

/// IDWriteFontList::GetFont。
///
/// # 契約
/// - 拒む: 家族でも一覧でもないポインタなら `End`。書けない出力先なら access violation
/// - 後: まず出力先を NULL にする。並びの中の番号なら新しい書体を書いて S_OK、外なら E_FAIL。最後のエラーは変えない @test(sake::guests dwfonts::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書体を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_font(ctx: &mut Ctx<'_, '_, Dwrite>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontList::GetFont";
    let (home, fonts) = listed(ctx, API, this.0)?;
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_family_names(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let (row, _) = family_at(ctx, "IDWriteFontFamily::GetFamilyNames", this.0)?;
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    made(ctx, out, Kind::Strings(texts(row.names)))
}

/// IDWriteFontFamily::GetFirstMatchingFont。
///
/// # 契約
/// - 拒む: 家族でないポインタか、書体の無い家族なら `End`。書けない出力先なら access violation
/// - 後: 頼まれた形に最も合う書体 ([`first_match`]) を書いて S_OK。最後のエラーは変えない @test(sake::guests dwfont::the_default_host_matches_windows) @test(sake::guests dwmatch::the_default_host_matches_windows) @test(sake::guests dwbold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書体を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber, EnumNumber, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn get_first_matching_font(ctx: &mut Ctx<'_, '_, Dwrite>, (this, weight, stretch, style, out): (ComObject, EnumNumber, EnumNumber, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFamily::GetFirstMatchingFont";
    let (row, home) = family_at(ctx, API, this.0)?;
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    let look = first_match(row, Shape { weight: weight.0.cast_signed(), stretch: stretch.0.cast_signed(), style: style.0.cast_signed() }).ok_or(unsupported(API, DwriteCase::EmptyFamily))?;
    font_made(ctx, API, out, (home, look))
}

/// IDWriteFontFamily::GetMatchingFonts。
///
/// # 契約
/// - 拒む: 家族でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 頼まれた形に合う順 ([`ranked`]) の書体の、新しい一覧を書いて S_OK。最後のエラーは変えない @test(sake::guests dwfont::the_default_host_matches_windows) @test(sake::guests dwmatch::the_default_host_matches_windows) @test(sake::guests dwbold::the_default_host_matches_windows) @test(sake::guests dwsim::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で、一覧を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber, EnumNumber, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn get_matching_fonts(ctx: &mut Ctx<'_, '_, Dwrite>, (this, weight, stretch, style, out): (ComObject, EnumNumber, EnumNumber, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontFamily::GetMatchingFonts";
    let (row, home) = family_at(ctx, API, this.0)?;
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    referenced(ctx, API, home.collection)?;
    referenced(ctx, API, home.family)?;
    made(ctx, out, Kind::List { home, fonts: ranked(row.real, Shape { weight: weight.0.cast_signed(), stretch: stretch.0.cast_signed(), style: style.0.cast_signed() }) })
}
