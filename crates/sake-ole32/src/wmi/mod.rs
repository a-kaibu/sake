//! WMI のインターフェイスの表と、状態を借りるビュー。処理は [`sake_ole32_core::wmi`]。

pub mod vtables;

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::ole32::Ole32;
use sake::win::ole32::com::Interface;
use sake::win::step::Guest;
use sake_ole32_core::wmi::calls::Instruments;
use sake_ole32_core::wmi::{Thing, wanted};

/// 仮想関数の表。
///
/// # 契約
/// - 後: 種類の表 @test(sake::guests wmi::the_default_host_matches_windows)
pub(crate) const fn interface(thing: Thing) -> &'static Interface {
    match thing {
        Thing::Locator => &vtables::IWBEMLOCATOR,
        Thing::Services => &vtables::IWBEMSERVICES,
        Thing::Rows { .. } => &vtables::IENUMWBEMCLASSOBJECT,
        Thing::Row(_) => &vtables::IWBEMCLASSOBJECT,
    }
}

/// 場所を探す物を作り、`iid` のポインタを引く (CoCreateInstance の作り手)。
///
/// # 契約
/// - 拒む: 測っていない IID、区画を作れなければ `End`
/// - 後: 答えない IID なら `None` (物は残らない)。他は参照 1 の新しい物 @test(sake::guests wmi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, [u8; 16]) -> Result<Option<u32>, End>)]
pub(crate) fn activate(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, iid: [u8; 16]) -> Result<Option<u32>, End> {
    if !wanted(iid).map_err(|case| unsupported(api, case))? {
        return Ok(None);
    }
    let addr = ctx.com_object(interface(Thing::Locator))?;
    ctx.dll_mut().wmi.insert(addr, Thing::Locator);
    Ok(Some(addr))
}

/// WMI の方法が借りる状態。
pub(crate) fn instruments<'a>(ctx: &'a mut Ctx<'_, '_, Ole32>) -> Instruments<'a> {
    let process = ctx.process();
    let (ole32, _, env) = ctx.neighbours();
    Instruments { guest: Guest::new(env, process), wmi: &mut ole32.wmi }
}
