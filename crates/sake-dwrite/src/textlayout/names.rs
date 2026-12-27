//! IDWriteTextLayout の、範囲の家族の名前・地域の名前・字の間の方法。

use super::super::api::E_INVALIDARG;
use super::super::factory::string;
use super::super::layout::state::Style;
use sake_dwrite_core::tags::lower;
use super::super::locale::tagged;
use super::super::text::{measured, name_written};
use super::super::{Dwrite, real};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, DataLength, Index, SingleBits};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use super::{layout_at, styled, style_given};

/// 0 で終わる名前の引数を読む。
///
/// # 契約
/// - 拒む: レイアウトでないポインタか、終わらない名前なら `End`
/// - 後: 名前の単位。NULL なら E_INVALIDARG、読めなければ access violation の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, Va) -> Result<Result<Vec<u16>, Reply>, End>)]
fn named(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, name: Va) -> Result<Result<Vec<u16>, Reply>, End> {
    layout_at(ctx, api, this)?;
    if name.get() == 0 { Ok(Err(Reply::Return(E_INVALIDARG))) } else { string(ctx, api, name) }
}

/// IDWriteTextLayout::SetFontFamilyName。
///
/// # 契約
/// - 拒む: レイアウトでないポインタか、終わらない名前なら `End`。読めない名前は access violation
/// - 後: 名前をそのまま範囲に据えて S_OK (集まりに無い名前と空の名前も受ける)。NULL は E_INVALIDARG、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, Index, DataLength)) -> Result<Reply, End>)]
pub(crate) fn set_range_font_family_name(ctx: &mut Ctx<'_, '_, Dwrite>, (this, name, first, length): (ComObject, Va, Index, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextLayout::SetFontFamilyName";
    match named(ctx, API, this.0, name)? {
        Ok(family) => styled(ctx, API, this.0, [first.0, length.0], true, |style| style.family.clone_from(&family)),
        Err(reply) => Ok(reply),
    }
}

/// IDWriteTextLayout::SetLocaleName。
///
/// # 契約
/// - 拒む: レイアウトでないポインタか、終わらない名前なら `End`。読めない名前は access violation
/// - 後: 名前の英字を小文字にして範囲に据えて S_OK。NULL と、受けない地域の名前 ([`tagged`]) は E_INVALIDARG、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, Index, DataLength)) -> Result<Reply, End>)]
pub(crate) fn set_range_locale_name(ctx: &mut Ctx<'_, '_, Dwrite>, (this, name, first, length): (ComObject, Va, Index, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextLayout::SetLocaleName";
    let mut locale = match named(ctx, API, this.0, name)? {
        Ok(locale) => locale,
        Err(reply) => return Ok(reply),
    };
    let accepted = tagged(&locale);
    for unit in &mut locale {
        *unit = lower(*unit);
    }
    styled(ctx, API, this.0, [first.0, length.0], accepted, |style| style.locale.clone_from(&locale))
}

/// IDWriteTextLayout::GetFontFamilyNameLength。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の書体の家族の名前の長さ (終わりの 0 を含めない) と、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn get_range_font_family_name_length(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextLayout::GetFontFamilyNameLength";
    let length = measured(layout_at(ctx, API, this.0)?.styles.at(position.0).value.family.len())?;
    style_given(ctx, API, (this.0, position.0), (&[out], range), |_| vec![length])
}

/// 位置 `position` の書式から `named` の選ぶ名前を `name` へ写す。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない写し先は access violation
/// - 後: 名前の写し ([`name_written`])。全て写せたときだけ、書式の同じ範囲も書く @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, (u32, u32), (Va, u32, Va), _) -> Result<Reply, End>)]
fn style_named(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, (this, position): (u32, u32), (name, size, range): (Va, u32, Va), named: impl Fn(&Style) -> Vec<u16>) -> Result<Reply, End> {
    let units = named(layout_at(ctx, api, this)?.styles.at(position).value);
    let reply = name_written(ctx, units, (name, size))?;
    if matches!(reply, Reply::Return(S_OK)) { style_given(ctx, api, (this, position), (&[], range), |_| Vec::new()) } else { Ok(reply) }
}

/// IDWriteTextLayout::GetFontFamilyName。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない写し先は access violation
/// - 後: 位置の書体の家族の名前の写し ([`name_written`])。全て写せたときだけ、書式の同じ範囲も書く @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(crate) fn get_range_font_family_name(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, name, size, range): (ComObject, Index, Va, DataLength, Va)) -> Result<Reply, End> {
    style_named(ctx, "IDWriteTextLayout::GetFontFamilyName", (this.0, position.0), (name, size.0, range), |style| style.family.clone())
}

/// IDWriteTextLayout::GetLocaleNameLength。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の地域の名前の長さ (終わりの 0 を含めない) と、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn get_range_locale_name_length(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextLayout::GetLocaleNameLength";
    let length = measured(layout_at(ctx, API, this.0)?.styles.at(position.0).value.locale.len())?;
    style_given(ctx, API, (this.0, position.0), (&[out], range), |_| vec![length])
}

/// IDWriteTextLayout::GetLocaleName。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない写し先は access violation
/// - 後: 位置の地域の名前の写し ([`name_written`])。全て写せたときだけ、書式の同じ範囲も書く @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(crate) fn get_range_locale_name(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, name, size, range): (ComObject, Index, Va, DataLength, Va)) -> Result<Reply, End> {
    style_named(ctx, "IDWriteTextLayout::GetLocaleName", (this.0, position.0), (name, size.0, range), |style| style.locale.clone())
}

/// IDWriteTextLayout1::SetCharacterSpacing。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: NaN でない前と後ろの間隔と、負でなく NaN でない最小の送りを範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`styled`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits, SingleBits, SingleBits, Index, DataLength)) -> Result<Reply, End>)]
pub(crate) fn set_character_spacing(ctx: &mut Ctx<'_, '_, Dwrite>, (this, leading, trailing, least, first, length): (ComObject, SingleBits, SingleBits, SingleBits, Index, DataLength)) -> Result<Reply, End> {
    let accepted = real::number(leading.0) && real::number(trailing.0) && real::not_negative(least.0);
    styled(ctx, "IDWriteTextLayout1::SetCharacterSpacing", this.0, [first.0, length.0], accepted, |style| style.gaps = [leading.0, trailing.0, least.0].map(f32::from_bits))
}

/// IDWriteTextLayout1::GetCharacterSpacing。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の前と後ろの間隔と最小の送りと、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn get_character_spacing(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, leading, trailing, least, range): (ComObject, Index, Va, Va, Va, Va)) -> Result<Reply, End> {
    style_given(ctx, "IDWriteTextLayout1::GetCharacterSpacing", (this.0, position.0), (&[leading, trailing, least], range), |style| style.gaps.map(f32::to_bits).to_vec())
}
