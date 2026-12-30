//! 資源の並びを手放す・取り戻す・置き場所を尋ねる方法 (IDXGIDevice2)。
//!
//! 実機 (guest/dxgiwork.golden・dxginotify.golden)。

use sake_winapi::args::{ComObject, Param};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::Kind;
use super::child::Child;
use super::lookup::{self, missing};
use super::resources::root_of;
use crate::cases::D3d11CoreCase;
use crate::lives::{Id, Objects, Refused};

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// DXGI_RESIDENCY_RESIDENT_IN_SHARED_MEMORY。
const SHARED_MEMORY: u32 = 2;

/// 並びの方法が見る、オブジェクトの表とゲストのメモリ。
pub struct Offering<'a> {
    /// オブジェクトの表。
    pub objects: &'a mut Objects<Kind>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl Offering<'_> {
    /// `list` に並ぶ `count` 個の面の、資源の番号。
    fn resources(&mut self, list: Va, count: u32) -> Result<Vec<Id>, Halt> {
        let mut ids = Vec::new();
        let mut at = list;
        for _ in 0..count {
            let pointer = u32::from_le_bytes(self.guest.read(at)?);
            at = at.wrapping_add(4);
            let id = self.objects.id(pointer).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
            let root = root_of(&lookup::object_of(self.objects, id)?.kind, id);
            if !matches!(lookup::object_of(self.objects, root)?.kind, Kind::Child(Child::Resource(_))) {
                return Err(Halt::Refused(D3d11CoreCase::NotResource.into()));
            }
            ids.push(id);
        }
        Ok(ids)
    }

    /// `out` から同じ語 `word` を `count` 個並べて書く。
    fn fill(&mut self, out: Va, word: u32, count: usize) -> Result<(), Halt> {
        let mut at = out;
        for _ in 0..count {
            self.guest.write(at, &word.to_le_bytes())?;
            at = at.wrapping_add(4);
        }
        Ok(())
    }

    /// 全てを手放した (`offered`) か取り戻した状態にする。
    fn offered(&mut self, ids: &[Id], offered: bool) -> Result<bool, Halt> {
        self.objects.offer(ids, offered).map_err(|why| match why {
            Refused::Full => Halt::Exhausted(kome::Resource::Objects),
            Refused::Missing | Refused::NotHeld => missing("DXGI のオブジェクトが無い"),
        })
    }
}

/// IDXGIDevice::QueryResourceResidency。
///
/// # 契約
/// - 拒む: 装置でない、資源でないポインタ、読み書きできない番地
/// - 後: 並びか出力先が NULL なら E_INVALIDARG。他は資源の数だけ DXGI_RESIDENCY_RESIDENT_IN_SHARED_MEMORY を書いて S_OK @test(sake_d3d11_core::object::offering::tests::residency_is_told_for_each_resource) @test(sake::guests dxgiwork::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn query_residency(mut offering: Offering<'_>, (this, list, out, count): (ComObject, Va, Va, Param)) -> Result<Answer, Halt> {
    lookup::device(offering.objects, this.0)?;
    if list.get() == 0 || out.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let ids = offering.resources(list, count.0)?;
    offering.fill(out, SHARED_MEMORY, ids.len())?;
    Ok(Answer::new(0))
}

/// IDXGIDevice2::OfferResources。
///
/// # 契約
/// - 拒む: 装置でない、資源でないポインタ、読めない番地
/// - 後: 順が 1 から 3 の外か、並びが NULL で数が 0 でないか、手放したままの資源があれば E_INVALIDARG で何も変えない。他は全てを手放して S_OK @test(sake_d3d11_core::object::offering::tests::offered_resources_are_reclaimed_once) @test(sake::guests dxgiwork::the_default_host_matches_windows) @test(sake::guests dxginotify::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn offer_resources(mut offering: Offering<'_>, (this, count, list, priority): (ComObject, Param, Va, Param)) -> Result<Answer, Halt> {
    lookup::device(offering.objects, this.0)?;
    if !(1..=3).contains(&priority.0) || (list.get() == 0 && count.0 != 0) {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let ids = offering.resources(list, count.0)?;
    let done = offering.offered(&ids, true)?;
    Ok(Answer::new(if done { 0 } else { E_INVALIDARG }))
}

/// IDXGIDevice2::ReclaimResources。
///
/// # 契約
/// - 拒む: 装置でない、資源でないポインタ、読み書きできない番地、数が 0
/// - 後: 並びが NULL か、手放していない資源があれば E_INVALIDARG で何も変えない。他は全てを取り戻し、出力先があれば資源ごとに FALSE (捨てていない) を書いて S_OK @test(sake_d3d11_core::object::offering::tests::offered_resources_are_reclaimed_once) @test(sake::guests dxgiwork::the_default_host_matches_windows) @test(sake::guests dxginotify::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒む場合。
pub fn reclaim_resources(mut offering: Offering<'_>, (this, count, list, discarded): (ComObject, Param, Va, Va)) -> Result<Answer, Halt> {
    lookup::device(offering.objects, this.0)?;
    if list.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    if count.0 == 0 {
        return Err(Halt::Refused(D3d11CoreCase::ReclaimNothing.into()));
    }
    let ids = offering.resources(list, count.0)?;
    if !offering.offered(&ids, false)? {
        return Ok(Answer::new(E_INVALIDARG));
    }
    if discarded.get() != 0 {
        offering.fill(discarded, 0, ids.len())?;
    }
    Ok(Answer::new(0))
}

#[cfg(test)]
mod tests;
