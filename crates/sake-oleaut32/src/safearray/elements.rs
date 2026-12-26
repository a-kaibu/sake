//! 放すものを持つ要素 (BSTR・オブジェクト・VARIANT) を、番地の順に一つずつ放す・写す・入れ替える。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use crate::Oleaut32;
use crate::answer::{Stop, put, word_at};
use crate::work::{Op, Errand};
use crate::{bstr, variant};

use super::Array;
use sake_oleaut32_core::layout::Owned;

#[cfg(kani)]
mod proofs;

/// 要素にすること。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub(crate) enum Job {
    /// 放す。
    #[save(1)]
    Drop,
    /// 前の値を放して (0 の要素は何も持たない)、番地 `from` から写す。
    #[save(2)]
    Replace {
        /// 元の要素の番地。
        #[save(1)]
        from: u32,
    },
}

/// 残りの要素。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub(crate) struct Elements {
    #[save(1)]
    owned: Owned,
    /// 次の要素の番地。
    #[save(2)]
    at: u32,
    /// 要素の大きさ。
    #[save(3)]
    stride: u32,
    /// 残りの数。
    #[save(4)]
    left: u32,
    #[save(5)]
    job: Job,
}

impl Elements {
    /// 配列 `array` のデータの `from` バイト目から `to` バイト目の前までの要素。
    ///
    /// # 契約
    /// - 後: 範囲に収まる要素だけ。範囲が空か要素の大きさが 0 なら一つも無い @kani(safearray_elements_stay_inside)
    ///
    /// 篩型で絞らない: 位置はどの値でも (32 ビットで回る)
    pub(super) fn new(owned: Owned, array: Array, from: u32, to: u32, job: Job) -> Elements {
        let left = to.saturating_sub(from).checked_div(array.element).absent(Absent::DividedByZero, 0);
        Elements { owned, at: array.data.wrapping_add(from), stride: array.element, left, job }
    }

    /// 次の要素の後の残り。
    ///
    /// # 契約
    /// - 拒む: 残っていなければ `None`
    /// - 後: 一つ少なく、要素と元の番地が要素一つ分進む @kani(safearray_elements_stay_inside)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    fn rest(self) -> Option<Elements> {
        let left = self.left.checked_sub(1)?;
        let job = match self.job {
            Job::Drop => Job::Drop,
            Job::Replace { from } => Job::Replace { from: from.wrapping_add(self.stride) },
        };
        Some(Elements { at: self.at.wrapping_add(self.stride), left, job, ..self })
    }
}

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
    let Some(rest) = elements.rest() else { return Ok(()) };
    let at = elements.at;
    work.next(&[Op::Elements(rest)]);
    match (elements.owned, elements.job) {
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
