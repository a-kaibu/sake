//! VariantChangeType と VariantChangeTypeEx。

use sake::end::End;
use sake::win::Reply;
use sake::win::args::{Flags, LocaleNumber as LocaleId, ValueType};
use sake::win::ctx::Ctx;
use crate::Oleaut32;
use crate::work::{Called, Errand, start};
use sake::guest::Va;
use sake_oleaut32_core::change::Asked;
use super::change;

/// `VariantChangeType(行き先, 元, 旗, 種類)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 既定のロケールの [`change`] @test(sake::guests varflag::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, Flags, ValueType)) -> Result<Reply, End>)]
pub(super) fn variant_change_type(ctx: &mut Ctx<'_, '_, Oleaut32>, (to, from, flags, kind): (Va, Va, Flags, ValueType)) -> Result<Reply, End> {
    changed(ctx, Called::VariantChangeType, (to.get(), from.get()), (0, flags.0, kind.0))
}

/// `VariantChangeTypeEx(行き先, 元, ロケール, 旗, 種類)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`change`] @test(sake::guests varflag::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, LocaleId, Flags, ValueType)) -> Result<Reply, End>)]
pub(super) fn variant_change_type_ex(ctx: &mut Ctx<'_, '_, Oleaut32>, (to, from, locale, flags, kind): (Va, Va, LocaleId, Flags, ValueType)) -> Result<Reply, End> {
    changed(ctx, Called::VariantChangeTypeEx, (to.get(), from.get()), (locale.0, flags.0, kind.0))
}

/// 種類を変える二つの関数の本体。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 旗と種類は下の 16 ビットだけを見て [`change`] @test(sake::guests varflag::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Called, (u32, u32), (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn changed(ctx: &mut Ctx<'_, '_, Oleaut32>, api: Called, (to, from): (u32, u32), (locale, flags, kind): (u32, u32, u32)) -> Result<Reply, End> {
    let short = |word: u32| {
        let [a, b, ..] = word.to_le_bytes();
        u16::from_le_bytes([a, b])
    };
    let mut work = Errand::new(api);
    let first = change(ctx, &mut work, to, from, Asked { kind: short(kind), flags: short(flags), locale });
    start(ctx, work, first)
}
