//! IDWriteTextLayout の、範囲の家族の名前・地域の名前・字の間の方法。

use super::super::api::E_INVALIDARG;
use super::super::factory::string;
use sake_dwrite_core::tags::lower;
use super::super::locale::tagged;
use super::super::{Dwrite, real};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, SingleBits};
use crate::range::TextRange;
use sake::win::ctx::Ctx;
use super::{layout_at, styled};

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
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, TextRange)) -> Result<Reply, End>)]
pub(crate) fn set_range_font_family_name(ctx: &mut Ctx<'_, '_, Dwrite>, (this, name, range): (ComObject, Va, TextRange)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextLayout::SetFontFamilyName";
    match named(ctx, API, this.0, name)? {
        Ok(family) => styled(ctx, API, this.0, range.words(), true, |style| style.family.clone_from(&family)),
        Err(reply) => Ok(reply),
    }
}

/// IDWriteTextLayout::SetLocaleName。
///
/// # 契約
/// - 拒む: レイアウトでないポインタか、終わらない名前なら `End`。読めない名前は access violation
/// - 後: 名前の英字を小文字にして範囲に据えて S_OK。NULL と、受けない地域の名前 ([`tagged`]) は E_INVALIDARG、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, TextRange)) -> Result<Reply, End>)]
pub(crate) fn set_range_locale_name(ctx: &mut Ctx<'_, '_, Dwrite>, (this, name, range): (ComObject, Va, TextRange)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextLayout::SetLocaleName";
    let mut locale = match named(ctx, API, this.0, name)? {
        Ok(locale) => locale,
        Err(reply) => return Ok(reply),
    };
    let accepted = tagged(&locale);
    for unit in &mut locale {
        *unit = lower(*unit);
    }
    styled(ctx, API, this.0, range.words(), accepted, |style| style.locale.clone_from(&locale))
}

/// IDWriteTextLayout1::SetCharacterSpacing。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: NaN でない前と後ろの間隔と、負でなく NaN でない最小の送りを範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`styled`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits, SingleBits, SingleBits, TextRange)) -> Result<Reply, End>)]
pub(crate) fn set_character_spacing(ctx: &mut Ctx<'_, '_, Dwrite>, (this, leading, trailing, least, range): (ComObject, SingleBits, SingleBits, SingleBits, TextRange)) -> Result<Reply, End> {
    let accepted = real::number(leading.0) && real::number(trailing.0) && real::not_negative(least.0);
    styled(ctx, "IDWriteTextLayout1::SetCharacterSpacing", this.0, range.words(), accepted, |style| style.gaps = [leading.0, trailing.0, least.0].map(f32::from_bits))
}
