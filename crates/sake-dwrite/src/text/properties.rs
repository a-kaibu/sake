//! IDWriteTextFormat の、フォント、切り方、行の間隔、代わりのフォント、集まり、軸の方法。

use sake::win::portable::WordOut;
use super::{format, format_mut, given, name, measured, taken};
use super::super::api::{E_INVALIDARG, answered};
use super::super::cases::DwriteCase;
use super::super::format::{Shown, Spacing, Trimming};
use super::super::held::referenced;
use super::super::Dwrite;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength, EnumNumber, SingleBits};
use sake::win::ctx::Ctx;
use sake::win::series::{Method, methods};
use sake::win::ole32::com::S_OK;

/// IDWriteTextFormat::GetFontWeight。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 太さ @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn get_font_weight(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(format(ctx, "IDWriteTextFormat::GetFontWeight", this.0)?.shown(Shown::Weight))
}

/// IDWriteTextFormat::GetFontStyle。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 傾き @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn get_font_style(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(format(ctx, "IDWriteTextFormat::GetFontStyle", this.0)?.shown(Shown::Style))
}

/// IDWriteTextFormat::GetFontStretch。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 幅 @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn get_font_stretch(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(format(ctx, "IDWriteTextFormat::GetFontStretch", this.0)?.shown(Shown::Stretch))
}

/// IDWriteTextFormat::GetFontSize。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 大きさ (小数) @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn get_font_size(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(format(ctx, "IDWriteTextFormat::GetFontSize", this.0)?.shown(Shown::Size))
}

/// IDWriteTextFormat::GetFontFamilyNameLength。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: ファミリーの名前 (渡されたまま)の、終わりの 0 を含めない長さ @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn get_font_family_name_length(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    measured(format(ctx, "IDWriteTextFormat::GetFontFamilyNameLength", this.0)?.family.len()).map(Reply::Return)
}

/// IDWriteTextFormat::GetFontFamilyName。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。写し先が NULL なら `End`、書けなければ access violation
/// - 後: ファミリーの名前 (渡されたまま)を [`name`] で写す @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(crate) fn get_font_family_name(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out, size): (ComObject, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextFormat::GetFontFamilyName";
    let units = format(ctx, API, this.0)?.family.clone();
    name(ctx, API, units, (out, size.0))
}

/// IDWriteTextFormat::GetLocaleNameLength。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 地域の名前 (英字は小文字)の、終わりの 0 を含めない長さ @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn get_locale_name_length(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    measured(format(ctx, "IDWriteTextFormat::GetLocaleNameLength", this.0)?.locale.len()).map(Reply::Return)
}

/// IDWriteTextFormat::GetLocaleName。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。写し先が NULL なら `End`、書けなければ access violation
/// - 後: 地域の名前 (英字は小文字)を [`name`] で写す @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(crate) fn get_locale_name(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out, size): (ComObject, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextFormat::GetLocaleName";
    let units = format(ctx, API, this.0)?.locale.clone();
    name(ctx, API, units, (out, size.0))
}

/// IDWriteTextFormat::SetTrimming。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。切り方を読めなければ access violation。印の仮想関数の表を読めなければ access violation
/// - 後: 受ける切り方なら印と共に据えて、新しい印の AddRef と前の印の Release を呼んで S_OK。NULL の切り方と受けない切り方は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwinline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, ComObject)) -> Result<Reply, End>)]
pub(crate) fn set_trimming(ctx: &mut Ctx<'_, '_, Dwrite>, (this, options, sign): (ComObject, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextFormat::SetTrimming";
    format(ctx, API, this.0)?;
    if options.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let words = match ctx.read_or_raise::<[u32; 3]>(options)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let trimming = Trimming::of(words);
    if !trimming.accepted() {
        return Ok(taken(false));
    }
    let format = format_mut(ctx, API, this.0)?;
    format.trimming = trimming;
    let old = core::mem::replace(&mut format.sign, sign.0);
    let held = (sign.0 != 0).then_some(Method::add_ref(sign.0));
    let dropped = (old != 0).then_some(Method::release(old));
    methods(ctx, held.into_iter().chain(dropped).collect(), S_OK)
}

/// IDWriteTextFormat::GetTrimming。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。書けなければ access violation
/// - 後: 切り方の三つの語と、切った印 (参照を一つ増やしたもの。無ければ NULL) を書いて S_OK @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwinline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, WordOut)) -> Result<Reply, End>)]
pub(crate) fn get_trimming(ctx: &mut Ctx<'_, '_, Dwrite>, (this, options, sign): (ComObject, Va, WordOut)) -> Result<Reply, End> {
    let shape = format(ctx, "IDWriteTextFormat::GetTrimming", this.0)?;
    let (words, object) = (shape.trimming.words(), shape.sign);
    if let Err(reply) = ctx.write_or_raise(options, &words.map(u32::to_le_bytes).concat())? {
        return Ok(reply);
    }
    let reply = answered(ctx, sign, object)?;
    if object != 0 && matches!(reply, Reply::Return(S_OK)) { methods(ctx, vec![Method::add_ref(object)], S_OK) } else { Ok(reply) }
}

/// 行の間隔を据える。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける間隔なら据えて S_OK、他は何も変えずに E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, Spacing) -> Result<Reply, End>)]
fn space(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, spacing: Spacing) -> Result<Reply, End> {
    let format = format_mut(ctx, api, this)?;
    let accepted = spacing.accepted();
    if accepted {
        format.spacing = spacing;
    }
    Ok(taken(accepted))
}

/// IDWriteTextFormat::SetLineSpacing。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら、前に置く割合とフォントの間隔の使い方を 0 にして据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber, SingleBits, SingleBits)) -> Result<Reply, End>)]
pub(crate) fn set_line_spacing(ctx: &mut Ctx<'_, '_, Dwrite>, (this, method, height, baseline): (ComObject, EnumNumber, SingleBits, SingleBits)) -> Result<Reply, End> {
    space(ctx, "IDWriteTextFormat::SetLineSpacing", this.0, Spacing::of([method.0, height.0, baseline.0, 0, 0]))
}

/// IDWriteTextFormat::GetLineSpacing。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。書けなければ access violation
/// - 後: 決め方・高さ・基線を順に書いて S_OK @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn get_line_spacing(ctx: &mut Ctx<'_, '_, Dwrite>, (this, method, height, baseline): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    let [first, second, third, ..] = format(ctx, "IDWriteTextFormat::GetLineSpacing", this.0)?.spacing.words();
    for (out, word) in [(method, first), (height, second), (baseline, third)] {
        if let Err(reply) = ctx.write_or_raise(out, &word.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(S_OK))
}

/// IDWriteTextFormat2::SetLineSpacing。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。読めなければ access violation
/// - 後: 受ける五つの値なら据えて S_OK。NULL と受けない値は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn set_line_spacing_2(ctx: &mut Ctx<'_, '_, Dwrite>, (this, options): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextFormat2::SetLineSpacing";
    format(ctx, API, this.0)?;
    if options.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    match ctx.read_or_raise::<[u32; 5]>(options)? {
        Ok(words) => space(ctx, API, this.0, Spacing::of(words)),
        Err(reply) => Ok(reply),
    }
}

/// IDWriteTextFormat2::GetLineSpacing。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。書けなければ access violation
/// - 後: 五つの値を書いて S_OK @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn get_line_spacing_2(ctx: &mut Ctx<'_, '_, Dwrite>, (this, options): (ComObject, Va)) -> Result<Reply, End> {
    let words = format(ctx, "IDWriteTextFormat2::GetLineSpacing", this.0)?.spacing.words();
    given(ctx, options, &words)
}

/// IDWriteTextFormat::SetFontFallback。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。NULL でない代わりのフォントなら `End`
/// - 後: NULL (機械の代わりのフォント) を据えて S_OK @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(crate) fn set_font_fallback(ctx: &mut Ctx<'_, '_, Dwrite>, (this, fallback): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextFormat::SetFontFallback";
    format(ctx, API, this.0)?;
    if fallback.0 != 0 {
        return Err(unsupported(API, DwriteCase::GuestFallback));
    }
    Ok(Reply::Return(S_OK))
}

/// IDWriteTextFormat::GetFontCollection。
///
/// # 契約
/// - 拒む: 形式でないポインタか、ゲストが集まりを多く放して忘れていれば `End`。書けなければ access violation
/// - 後: 作ったときに持った集まりの参照を一つ増やしてから書いて S_OK (書けなくても参照は増えたまま) @test(sake::guests dwcollect::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, WordOut)) -> Result<Reply, End>)]
pub(crate) fn get_font_collection(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, WordOut)) -> Result<Reply, End> {
    const API: &str = "IDWriteTextFormat::GetFontCollection";
    let collection = format(ctx, API, this.0)?.collection;
    referenced(ctx, API, collection)?;
    answered(ctx, out, collection)
}

/// IDWriteTextFormat::GetFontFallback。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`。書けなければ access violation
/// - 後: NULL (機械の代わりのフォント) を書いて S_OK @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, WordOut)) -> Result<Reply, End>)]
pub(crate) fn get_font_fallback(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, WordOut)) -> Result<Reply, End> {
    format(ctx, "IDWriteTextFormat::GetFontFallback", this.0)?;
    answered(ctx, out, 0)
}

/// IDWriteTextFormat::GetFontAxisValueCount。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 据えた軸の値の数 (CreateTextFormat の形式は 0) @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn get_font_axis_value_count(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    format(ctx, "IDWriteTextFormat::GetFontAxisValueCount", this.0)?;
    Ok(Reply::Return(0))
}
