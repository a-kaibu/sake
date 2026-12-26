//! 放すものを持つ要素 (BSTR・オブジェクト・VARIANT) を、番地の順に一つずつ放す・写す・入れ替える。

use sake::guest::Va;
use sake::win::ctx::Ctx;
use crate::Oleaut32;
use crate::answer::{Stop, put, word_at};
use crate::work::{Op, Errand};
use crate::{bstr, variant};

use sake_oleaut32_core::descriptor::{Elements, Job};
use sake_oleaut32_core::layout::Owned;

/// BSTR `string` の写し。NULL は NULL のまま。
///
/// # 契約
/// - 拒む: 取れなければ E_OUTOFMEMORY の答え、kome の失敗なら `End`
/// - 後: 新しい BSTR @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<u32, Stop>)]
pub(super) fn text(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, string: u32) -> Result<u32, Stop> {
    if string == 0 { Ok(0) } else { bstr::duplicate(ctx, api, string) }
}

/// 次の要素を進め、残りの手順を積む。
///
/// # 契約
/// - 拒む: 写せない要素の失敗の答え、測っていない使い方と kome の失敗なら `End`
/// - 後: 要素一つの手順の後に、残りの要素 @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 要素を書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, Elements) -> Result<(), Stop>)]
pub(crate) fn step(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, elements: Elements) -> Result<(), Stop> {
    let Some((element, rest)) = elements.step() else { return Ok(()) };
    let at = element.at;
    work.next(&[Op::Elements(rest)]);
    match (element.owned, element.job) {
        (Owned::Text, Job::Drop) => {
            let string = word_at(ctx, at)?;
            work.next(&[Op::FreeText(string)]);
        }
        (Owned::Text, Job::Replace { from }) => {
            let string = word_at(ctx, from)?;
            let old = word_at(ctx, at)?;
            let copy = text(ctx, work.api(), string)?;
            put(ctx, Va::new(at), &copy.to_le_bytes())?;
            work.next(&[Op::FreeText(old)]);
        }
        (Owned::Object, Job::Drop) => {
            let object = word_at(ctx, at)?;
            work.next(&[Op::Release(object)]);
        }
        (Owned::Object, Job::Replace { from }) => {
            let object = word_at(ctx, from)?;
            let old = word_at(ctx, at)?;
            put(ctx, Va::new(at), &object.to_le_bytes())?;
            work.next(&[Op::Keep(object), Op::Release(old)]);
        }
        (Owned::Variant, Job::Drop) => work.next(&[Op::Clear { at, quiet: true }]),
        (Owned::Variant, Job::Replace { from }) => variant::assign(ctx, work, at, from)?,
    }
    Ok(())
}
