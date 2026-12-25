//! 地域ごとの文字列 (IDWriteLocalizedStrings) の方法。

use super::api::E_INVALIDARG;
use super::cases::DwriteCase;
use super::collection::{E_FAIL, at, found};
use super::factory::string;
use super::fonts::{Texts, alike};
use super::held::kind_at;
use super::object::Kind;
use super::text::{SHORT_BUFFER, given, measured, name_written};
use super::Dwrite;
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::args::{ComObject, DataLength, Index};
use crate::win::ctx::Ctx;
use crate::win::ole32::com::S_OK;

/// 文字列のどちらか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// 地域の名前。
    Locale,
    /// 文字列。
    Text,
}

/// ポインタ `this` の文字列の並び。
///
/// # 契約
/// - 拒む: 文字列のポインタでなければ `End`
/// - 後: 地域と文字列の並びを貸す @test(sake::guests dwfont::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn strings<'a>(ctx: &'a Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<&'a Texts, End> {
    let Kind::Strings(texts) = kind_at(ctx, api, this)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    Ok(texts)
}

/// `this` の `index` 番目の `part` の写し。
///
/// # 契約
/// - 拒む: 文字列のポインタでなければ `End`
/// - 後: 地域の名前か文字列の単位の並び。並びの外の番号なら `None` @test(sake::guests dwfont::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (範囲を確かめる)
fn part(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, (this, index): (u32, u32), part: Part) -> Result<Option<Vec<u16>>, End> {
    Ok(at(strings(ctx, api, this)?, index).map(|(locale, text)| match part {
        Part::Locale => locale.encode_utf16().collect(),
        Part::Text => text.clone(),
    }))
}

/// `this` の `index` 番目の `which` の長さを `out` へ書く。
///
/// # 契約
/// - 拒む: 文字列のポインタでなければ `End`。書けない出力先なら access violation
/// - 後: 終わりの 0 を含めない単位の数を書いて S_OK。並びの外の番号なら 0xFFFFFFFF を書いて E_FAIL。最後のエラーは変えない @test(sake::guests dwfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, (u32, u32, Va), Part) -> Result<Reply, End>)]
fn length(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, (this, index, out): (u32, u32, Va), which: Part) -> Result<Reply, End> {
    let Some(units) = part(ctx, api, (this, index), which)? else {
        return Ok(ctx.write_or_raise(out, &u32::MAX.to_le_bytes())?.err().unwrap_or(Reply::Return(E_FAIL)));
    };
    given(ctx, out, &[measured(units.len())?])
}

/// `this` の `index` 番目の `which` を `size` 単位の入れ物 `out` へ写す。
///
/// # 契約
/// - 拒む: 文字列のポインタでなければ `End`。書けない入れ物は access violation
/// - 後: 大きさが 0 なら何も書かずに足りない失敗。並びの外の番号なら 0 だけを書いて E_FAIL。他は [`name_written`] の写し方。最後のエラーは変えない @test(sake::guests dwfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, (u32, u32, Va, u32), Part) -> Result<Reply, End>)]
fn copied(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, (this, index, out, size): (u32, u32, Va, u32), which: Part) -> Result<Reply, End> {
    let units = part(ctx, api, (this, index), which)?;
    if size == 0 {
        return Ok(Reply::Return(SHORT_BUFFER));
    }
    let Some(units) = units else {
        return Ok(ctx.write_or_raise(out, &[0; 2])?.err().unwrap_or(Reply::Return(E_FAIL)));
    };
    name_written(ctx, units, (out, size))
}

/// IDWriteLocalizedStrings::GetCount。
///
/// # 契約
/// - 拒む: 文字列でないポインタなら `End`
/// - 後: 文字列の数 @test(sake::guests dwfont::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_count(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    measured(strings(ctx, "IDWriteLocalizedStrings::GetCount", this.0)?.len()).map(Reply::Return)
}

/// IDWriteLocalizedStrings::FindLocaleName。
///
/// # 契約
/// - 拒む: 文字列でないポインタなら `End`。読めない名前 (NULL の他) と書けない出力先は access violation
/// - 後: 大文字と小文字を区別せずに同じ地域の番号と 1、無ければ 0xFFFFFFFF と 0 を書いて S_OK。NULL の名前は 0xFFFFFFFF と 0 を書いて E_INVALIDARG。最後のエラーは変えない @test(sake::guests dwfont::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwfirstface::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn find_locale_name(ctx: &mut Ctx<'_, '_, Dwrite>, (this, name, index, exists): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteLocalizedStrings::FindLocaleName";
    strings(ctx, API, this.0)?;
    if let Err(reply) = found(ctx, (index, exists), None)? {
        return Ok(reply);
    }
    if name.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let name = match string(ctx, API, name)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    let position = strings(ctx, API, this.0)?.iter().position(|(locale, _)| alike(locale, &name));
    Ok(found(ctx, (index, exists), position)?.err().unwrap_or(Reply::Return(S_OK)))
}

/// IDWriteLocalizedStrings::GetLocaleNameLength。
///
/// # 契約
/// - 拒む: 文字列でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 地域の名前の長さを書いて S_OK。並びの外の番号は 0xFFFFFFFF を書いて E_FAIL @test(sake::guests dwfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_locale_name_length(ctx: &mut Ctx<'_, '_, Dwrite>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    length(ctx, "IDWriteLocalizedStrings::GetLocaleNameLength", (this.0, index.0, out), Part::Locale)
}

/// IDWriteLocalizedStrings::GetStringLength。
///
/// # 契約
/// - 拒む: 文字列でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 文字列の長さを書いて S_OK。並びの外の番号は 0xFFFFFFFF を書いて E_FAIL @test(sake::guests dwfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_string_length(ctx: &mut Ctx<'_, '_, Dwrite>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    length(ctx, "IDWriteLocalizedStrings::GetStringLength", (this.0, index.0, out), Part::Text)
}

/// IDWriteLocalizedStrings::GetLocaleName。
///
/// # 契約
/// - 拒む: 文字列でないポインタなら `End`。書けない入れ物は access violation
/// - 後: 地域の名前を入れ物へ写す。足りなければ入るだけ写して HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER)、並びの外の番号は E_FAIL @test(sake::guests dwfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_locale_name(ctx: &mut Ctx<'_, '_, Dwrite>, (this, index, out, size): (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    copied(ctx, "IDWriteLocalizedStrings::GetLocaleName", (this.0, index.0, out, size.0), Part::Locale)
}

/// IDWriteLocalizedStrings::GetString。
///
/// # 契約
/// - 拒む: 文字列でないポインタなら `End`。書けない入れ物は access violation
/// - 後: 文字列を入れ物へ写す。足りなければ入るだけ写して HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER)、並びの外の番号は E_FAIL @test(sake::guests dwfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_string(ctx: &mut Ctx<'_, '_, Dwrite>, (this, index, out, size): (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    copied(ctx, "IDWriteLocalizedStrings::GetString", (this.0, index.0, out, size.0), Part::Text)
}
