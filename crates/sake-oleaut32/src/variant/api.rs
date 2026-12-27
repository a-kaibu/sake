//! VARIANT の初期化・消去・複写の API。

use sake::end::End;
use sake::guest::Va;
use sake::win::portable::VariantAt;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use crate::Oleaut32;
use crate::answer::{S_OK, put, settled};
use crate::work::{Called, Errand, start};
use super::{assign, assign_target, clear};

/// `VariantInit(VARIANT)`。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 16 バイト全てを 0 にする @test(sake::guests varhold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va,)) -> Result<Reply, End>)]
pub(super) fn variant_init(ctx: &mut Ctx<'_, '_, Oleaut32>, (value,): (Va,)) -> Result<Reply, End> {
    settled(put(ctx, value, &[0; 16]).map(|()| S_OK))
}

/// `VariantClear(VARIANT)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`clear`] @test(sake::guests varhold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (VariantAt,)) -> Result<Reply, End>)]
pub(super) fn variant_clear(ctx: &mut Ctx<'_, '_, Oleaut32>, (value,): (VariantAt,)) -> Result<Reply, End> {
    let value = value.at();
    let mut work = Errand::new(Called::VariantClear);
    let first = clear(ctx, &mut work, value.get(), false);
    start(ctx, work, first)
}

/// `VariantCopy(行き先, 元)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`assign`] @test(sake::guests varhold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (VariantAt, VariantAt)) -> Result<Reply, End>)]
pub(super) fn variant_copy(ctx: &mut Ctx<'_, '_, Oleaut32>, (to, from): (VariantAt, VariantAt)) -> Result<Reply, End> {
    let (to, from) = (to.at(), from.at());
    let mut work = Errand::new(Called::VariantCopy);
    let first = assign(ctx, &mut work, to.get(), from.get());
    start(ctx, work, first)
}

/// `VariantCopyInd(行き先, 元)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`assign_target`] @test(sake::guests varhold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn variant_copy_ind(ctx: &mut Ctx<'_, '_, Oleaut32>, (to, from): (Va, Va)) -> Result<Reply, End> {
    let mut work = Errand::new(Called::VariantCopyInd);
    let first = assign_target(ctx, &mut work, to.get(), from.get());
    start(ctx, work, first)
}
