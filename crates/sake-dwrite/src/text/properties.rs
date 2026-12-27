//! IDWriteTextFormat の、切り方と、集まりと代わりのフォントのポインタを返す方法。

use sake::win::portable::WordOut;
use super::{format, format_mut, taken};
use super::super::api::{E_INVALIDARG, answered};
use super::super::format::Trimming;
use super::super::held::referenced;
use super::super::Dwrite;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::series::{Method, methods};
use sake::win::ole32::com::S_OK;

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
