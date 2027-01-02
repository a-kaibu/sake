//! 取った区画に、装置とスワップチェーンとその面を据える。

use sake_core::end::Broken;
use sake_ordered::BTreeMap;
use sake_raster::geom::Size;
use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::super::calling::{Calling, stopped};
use super::super::chain::{Backs, Chain, Flip};
use super::super::device::Device;
use super::super::image::{Image, POOL_DEFAULT, USAGE_RENDERTARGET};
use super::super::object::{ComKind, Kind, Object, Private, Surface};
use super::super::present::{AutoDepth, Present, FLIP};
use super::super::reset::used_interval_one;
use super::super::sizes::identity_ramp;
use super::super::state::State;
use super::super::surface::Shape;
use super::super::targets::depth_image;
use crate::common::lives::{pin, retain};
use crate::common::table::Table;

/// 区画を取る前に決めた、作る装置かスワップチェーン。
#[derive(Clone, Debug, Save)]
pub struct Planned {
    /// 装置を作るなら IDirect3D9、スワップチェーンを足すなら装置。
    pub(super) owner: u32,
    /// CreateDevice のアダプター・装置の種類・窓・振る舞いの旗。スワップチェーンを足すなら無い。
    pub(super) creation: Option<[u32; 4]>,
    /// 決めた設定 (窓は渡した語のまま)。
    pub(super) settled: Present,
    /// 出す窓。
    pub(super) window: u32,
    /// 設定の番地。
    pub(super) present: Va,
    /// 作った物を書く番地。
    pub(super) out: Va,
}

/// 区画が足りない。
const fn short() -> Halt {
    Halt::Broken(Broken::State("COM の区画が足りない"))
}

/// 新しい物を参照 `refs` で表に据える。
fn adopt(objects: &mut Table<Kind, Private>, at: u32, refs: u32, kind: Kind) {
    let owner = kind.owner();
    objects.insert(at, Object::new(refs, owner, kind));
}

/// CPU が Lock できない色の面 (画素は 0)。
fn hosted(shape: Shape) -> Result<Image, Halt> {
    Image::hosted(shape).ok_or(Halt::Broken(Broken::State("CPU が Lock できない面の大きさ")))
}

/// 設定 `settled` のスワップチェーン `chain` の裏の面を区画 `at` に据える。留めは呼ぶ側が付ける。
///
/// # 契約
/// - 拒む: 描く先にできない大きさなら止まる
/// - 後: 装置 `device` の、画素の全て 0 の裏の面 @test(super::tests::a_device_is_made_with_its_parts)
pub(super) fn backs(objects: &mut Table<Kind, Private>, (device, chain): (u32, u32), settled: Present, at: &[u32]) -> Result<Backs, Halt> {
    let shape = Shape { format: settled.format, usage: USAGE_RENDERTARGET, pool: POOL_DEFAULT, width: settled.width, height: settled.height, depth: 1 };
    for &surface in at {
        adopt(objects, surface, 0, Kind::Surface(Surface::Back { device, chain: Some(chain), image: hosted(shape)? }));
    }
    let (&first, later) = at.split_first().ok_or_else(short)?;
    // FLIP は裏の面が一つでも、表の面と入れ替わる。
    let flip = if later.is_empty() && settled.swap != FLIP { None } else { Some(Flip { later: later.to_vec(), front: hosted(shape)?.pixels }) };
    Ok(Backs { first, flip })
}

/// 設定の求める自動の深度の面を区画 `at` に参照 0 で据える。
///
/// # 契約
/// - 後: 求めていれば、裏の面の大きさの、装置 `device` の持つ面 @test(super::tests::a_device_is_made_with_its_parts)
pub(super) fn depth(objects: &mut Table<Kind, Private>, device: u32, settled: Present, at: &[u32]) -> Result<Option<u32>, Halt> {
    let AutoDepth::Made(format) = settled.depth else { return Ok(None) };
    let &surface = at.first().ok_or_else(short)?;
    let image = depth_image(format, Size { width: settled.width, height: settled.height }, [0, 0]);
    adopt(objects, surface, 0, Kind::Surface(Surface::Back { device, chain: None, image }));
    Ok(Some(surface))
}

/// 裏の面と自動の深度の面の区画。
pub(super) fn surfaces(settled: Present) -> impl Iterator<Item = ComKind> {
    let depth = usize::from(matches!(settled.depth, AutoDepth::Made(_)));
    core::iter::repeat_n(ComKind::Surface, sake_num::host_len(settled.count).saturating_add(depth))
}

impl Planned {
    /// CreateDevice の作る物。
    pub(super) const fn device([factory, adapter, kind, focus, behavior]: [u32; 5], settled: Present, window: u32, (present, out): (Va, Va)) -> Self {
        Planned { owner: factory, creation: Some([adapter, kind, focus, behavior]), settled, window, present, out }
    }

    /// CreateAdditionalSwapChain の作る物。
    pub(super) const fn chain(device: u32, settled: Present, window: u32, (present, out): (Va, Va)) -> Self {
        Planned { owner: device, creation: None, settled, window, present, out }
    }

    /// 取る区画。装置、スワップチェーン、裏の面、深度の面の順。
    pub(super) fn kinds(&self) -> Vec<ComKind> {
        let device = self.creation.map(|_| ComKind::Device);
        let surfaces = if self.creation.is_some() { surfaces(self.settled).collect() } else { vec![ComKind::Surface; sake_num::host_len(self.settled.count)] };
        device.into_iter().chain([ComKind::SwapChain]).chain(surfaces).collect()
    }

    /// 区画 `made` にスワップチェーンと裏の面を据える。
    fn chained(&self, objects: &mut Table<Kind, Private>, device: u32, made: &[u32]) -> Result<u32, Halt> {
        let (&chain, rest) = made.split_first().ok_or_else(short)?;
        let settled = self.settled.onto(self.window);
        let count = sake_num::host_len(settled.count);
        let backs = backs(objects, (device, chain), settled, rest.get(..count).ok_or_else(short)?)?;
        let kept = backs.all();
        adopt(objects, chain, 0, Kind::SwapChain(Chain { device, settled, backs }));
        for surface in kept {
            pin(objects, surface).map_err(stopped)?;
        }
        Ok(chain)
    }

    /// 装置 `self.owner` のスワップチェーンを足し、参照を一つ持たせる。
    ///
    /// # 契約
    /// - 後: 参照 1 の新しいスワップチェーンの番地。装置の参照は一つ増える @test(super::tests::an_additional_chain_is_checked_before_it_is_made)
    pub(super) fn add(&self, calling: &mut Calling<'_>, made: &[u32]) -> Result<u32, Halt> {
        let chain = self.chained(calling.objects, self.owner, made)?;
        retain(calling.objects, chain).map_err(stopped)?;
        Ok(chain)
    }

    /// 参照 1 の装置と、そのスワップチェーンと面を据え、IDirect3D9 の参照を一つ取る。返すのは装置と振る舞いの旗。
    ///
    /// # 契約
    /// - 後: 装置が部品を留めた @test(super::tests::a_device_is_made_with_its_parts)
    pub(super) fn build(&self, calling: &mut Calling<'_>, made: &[u32]) -> Result<(u32, u32), Halt> {
        let creation @ [_, _, _, behavior] = self.creation.ok_or(Halt::Broken(Broken::State("装置でない物を装置として作る")))?;
        let (&at, rest) = made.split_first().ok_or_else(short)?;
        let objects = &mut *calling.objects;
        let chain = self.chained(objects, at, rest)?;
        let count = sake_num::host_len(self.settled.count);
        let depth = depth(objects, at, self.settled, rest.get(count.saturating_add(1)..).ok_or_else(short)?)?;
        let first = super::super::inquiry::chain(objects, chain)?.backs.first;
        let state = State::new(depth.is_some(), Size { width: self.settled.width, height: self.settled.height });
        let device = Device { factory: self.owner, creation, chain, depth, target: first, clip_status: [0, u32::MAX], palettes: BTreeMap::new(), gamma: identity_ramp(), implied: BTreeMap::new(), counting: BTreeMap::new(), state, lost: false, used_interval_one: used_interval_one(false, self.settled.interval) };
        let kept = device.pinned();
        adopt(objects, at, 1, Kind::Device(Box::new(device)));
        for object in kept {
            pin(objects, object).map_err(stopped)?;
        }
        retain(objects, self.owner).map_err(stopped)?;
        Ok((at, behavior))
    }

}
