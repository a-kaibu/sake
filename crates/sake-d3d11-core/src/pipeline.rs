//! 文脈の口に結び付けた物と、結び付けるときに空にする口。
//!
//! 同じ番を書く口と読む口の両方には結び付けない。書く口に入れると、重なる番を見る読む口が空になり、書く口の見る番は読む口に入らない。
//! 物は番号 `I` で持ち、番号の見え方は呼ぶ側の閉包が答える。

use super::dxbc::Stage;
use super::resource::{Resource, Shape};
use super::view::View;
use sake_save::Save;
use std::collections::{BTreeMap, BTreeSet};

/// 描く先の口の数 (D3D11_SIMULTANEOUS_RENDER_TARGET_COUNT)。
pub const TARGETS: u32 = 8;

/// シェーダの段ごとの資源の口の数 (D3D11_COMMONSHADER_INPUT_RESOURCE_SLOT_COUNT)。
pub const RESOURCES: u32 = 128;

/// 順番の無い見え方の口の数 (D3D11_1_UAV_SLOT_COUNT)。
pub const VIEWS: u32 = 64;

/// 1.0。
const ONE: u32 = 0x3F80_0000;
/// 流し出す先の口の数 (D3D11_SO_BUFFER_SLOT_COUNT)。
pub const STREAMS: u32 = 4;
/// シェーダに見せられる定数の数の上限 (D3D11_REQ_CONSTANT_BUFFER_ELEMENT_COUNT)。
pub const WHOLE: u32 = 4096;

/// 最初の定数 `first` から `count` 個を見せられるか。
///
/// # 契約
/// - 後: どちらも 16 の倍数で、数が 4096 以下なら真 @test(sake::guests d3d11slots::the_default_host_matches_windows) @kani(d3d11_constant_ranges)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[must_use]
pub const fn fits([first, count]: [u32; 2]) -> bool {
    first.is_multiple_of(16) && count.is_multiple_of(16) && count <= WHOLE
}

/// 口。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Slot {
    /// 描く先。
    #[save(1)]
    Target(#[save(1)] u32),
    /// 深さとステンシル。
    #[save(2)]
    Depth,
    /// 混ぜ方。
    #[save(3)]
    Blend,
    /// 深さとステンシルの試し方。
    #[save(4)]
    DepthState,
    /// シェーダの資源。
    #[save(5)]
    Resource(#[save(1)] Stage, #[save(2)] u32),
    /// シェーダ。
    #[save(6)]
    Shader(#[save(1)] Stage),
    /// 頂点の並び。
    #[save(7)]
    Layout,
    /// 定数のバッファ。
    #[save(8)]
    Constants(#[save(1)] Stage, #[save(2)] u32),
    /// 標本の取り方。
    #[save(9)]
    Sampler(#[save(1)] Stage, #[save(2)] u32),
    /// 頂点のバッファ。
    #[save(10)]
    Vertex(#[save(1)] u32),
    /// 番号のバッファ。
    #[save(11)]
    Index,
    /// 塗り方。
    #[save(12)]
    Raster,
    /// 流し出す先のバッファ。
    #[save(13)]
    Stream(#[save(1)] u32),
    /// 描くかを決める条件。
    #[save(14)]
    Condition,
    /// 計算の段の、順番の無い見え方。
    #[save(15)]
    ComputeView(#[save(1)] u32),
    /// 描く先と並べる、順番の無い見え方。
    #[save(16)]
    OutputView(#[save(1)] u32),
}

impl Slot {
    /// 画素の段の書く口としての番号 (描く先と順番の無い見え方は、同じ番を分け合う)。
    ///
    /// # 契約
    /// - 拒む: 描く先でも、描く先と並べる見え方でもなければ `None` @test(sake::guests d3d11views::the_default_host_matches_windows)
    /// - 後: その番号 @test(sake::guests d3d11views::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (写すだけ)
    const fn shared_place(self) -> Option<u32> {
        match self {
            Slot::Target(at) | Slot::OutputView(at) => Some(at),
            Slot::Depth | Slot::Blend | Slot::DepthState | Slot::Resource(..) | Slot::Shader(_) | Slot::Layout | Slot::Constants(..) | Slot::Sampler(..) | Slot::Vertex(_) | Slot::Index | Slot::Raster | Slot::Stream(_) | Slot::Condition | Slot::ComputeView(_) => None,
        }
    }
}

/// 口と、入れる物 (`None` は空)。
pub type Change<I> = (Slot, Option<I>);

/// 見え方の番号と、その見え方。
pub type Seen<I> = (I, View<I>);

/// 口の物を替えたときの、内の参照の動き。
#[must_use = "数えないと、使っている物が消えるか、使わない物が残る"]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exchange<I> {
    /// 新しく持つ物。
    pub held: Option<I>,
    /// 手放す物。持つ物の後で手放す。
    pub released: Option<I>,
}

/// 渡された描く先と深さ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Targets<I> {
    /// 0 番からの描く先。
    pub slots: Vec<Option<Seen<I>>>,
    /// 深さ。
    pub depth: Option<Seen<I>>,
    /// 描く先の数。
    pub count: u32,
}

/// 結び付けを決められない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clash {
    /// 測っていない口の分け合い方。
    Shared,
    /// 書く口に見え方が無い (内部の不変条件の違反)。
    Lost,
}

/// 描く先と深さの組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// 一緒に結び付けられる。
    Together,
    /// 次元か寸法が違う (実機は何も変えない)。
    Sizes,
    /// 寸法が同じで、枚か標本の数が違う (測っていない)。
    Layers,
    /// 書くのを止めた深さがある (測っていない)。
    ReadOnly,
    /// 同じ番を見る二つがある (測っていない)。
    Twice,
}

/// 描く先と深さの見え方と資源 `parts` が、一緒に結び付けられるか。
///
/// # 契約
/// - 拒む: 見え方の番が資源に無ければ `None`
/// - 後: 次元と寸法、枚と標本の数、書くのを止めた深さ、同じ番の順に調べた最初の理由 @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11lines::the_default_host_matches_windows) @test(sake::guests d3d11buffers::the_default_host_matches_windows)
///
/// 篩型で絞らない: 見え方の並びはどれでも (比べるだけ)
#[must_use]
pub fn fit<I: Copy + PartialEq, M>(parts: &[(View<I>, &Resource<M>)]) -> Option<Fit> {
    let mut sizes = Vec::new();
    for (view, resource) in parts {
        let part = resource.at(view.range.mips.0, 0)?;
        let ([width, height, _], layers) = (part.level.size, view.range.slices.1);
        // バッファの幅は見える要素の数。
        let (width, layers) = if resource.shape == Shape::Buffer { (layers, 1) } else { (width, layers) };
        sizes.push(((resource.shape, width, height), (layers, resource.samples)));
    }
    let views: Vec<View<I>> = parts.iter().map(|(view, _)| *view).collect();
    let mut pairs = sizes.iter().zip(sizes.iter().skip(1));
    Some(if pairs.clone().any(|(one, other)| one.0 != other.0) {
        Fit::Sizes
    } else if pairs.any(|(one, other)| one.1 != other.1) {
        Fit::Layers
    } else if views.iter().any(View::read_only) {
        Fit::ReadOnly
    } else if doubled(&views) {
        Fit::Twice
    } else {
        Fit::Together
    })
}

/// 見え方の並びに、重なる番を見る二つがあるか。
///
/// # 契約
/// - 後: 二つがあれば真 @test(sake::guests d3d11views::the_default_host_matches_windows)
fn doubled<I: Copy + PartialEq>(views: &[View<I>]) -> bool {
    views.iter().enumerate().any(|(at, view)| views.iter().take(at).any(|other| other.overlaps(view)))
}

/// 書く口か。
///
/// # 契約
/// - 後: 描く先・深さ・順番の無い見え方の口なら真 @test(sake::guests d3d11views::the_default_host_matches_windows)
const fn written(slot: Slot) -> bool {
    matches!(slot, Slot::Target(_) | Slot::Depth | Slot::ComputeView(_) | Slot::OutputView(_))
}

/// 文脈の状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Pipeline<I: Ord> {
    /// 口に結び付けた物 (内の参照を一つずつ持つ)。
    #[save(1)]
    bound: BTreeMap<Slot, I>,
    /// 描く範囲 (D3D11_VIEWPORT の語)。
    #[save(2)]
    pub viewports: Vec<[u32; 6]>,
    /// 切り抜き (D3D11_RECT の語)。
    #[save(3)]
    pub scissors: Vec<[u32; 4]>,
    /// 混ぜる係数 (float の語)。
    #[save(4)]
    pub factor: [u32; 4],
    /// 標本の覆い。
    #[save(5)]
    pub mask: u32,
    /// ステンシルの基準。
    #[save(6)]
    pub reference: u32,
    /// 定数のバッファの見せる範囲 (最初の定数と数)。無ければ全体。
    #[save(7)]
    pub ranges: BTreeMap<(Stage, u32), [u32; 2]>,
    /// 頂点のバッファの歩幅とずれ。無ければどちらも 0。
    #[save(8)]
    pub vertices: BTreeMap<u32, [u32; 2]>,
    /// 番号のバッファの形とずれ。
    #[save(9)]
    pub index: [u32; 2],
    /// 頂点のつなぎ方 (D3D11_PRIMITIVE_TOPOLOGY)。
    #[save(10)]
    pub topology: u32,
    /// 条件がこの値なら描かない。
    #[save(11)]
    pub expected: u32,
    /// 始めて終えていない、描いた数を数える問い合わせ。
    #[save(12)]
    pub counting: BTreeSet<I>,
}

impl<I: Ord> Default for Pipeline<I> {
    fn default() -> Self {
        Pipeline {
            bound: BTreeMap::new(),
            viewports: Vec::new(),
            scissors: Vec::new(),
            factor: [ONE; 4],
            mask: u32::MAX,
            reference: 0,
            ranges: BTreeMap::new(),
            vertices: BTreeMap::new(),
            index: [0; 2],
            topology: 0,
            expected: 0,
            counting: BTreeSet::new(),
        }
    }
}

impl<I: Copy + Ord> Pipeline<I> {
    /// 口 `slot` に結び付いた物。
    ///
    /// # 契約
    /// - 拒む: 空なら `None`
    /// - 後: 結び付いた物の番号 @test(sake::guests d3d11draw::the_default_host_matches_windows)
    #[must_use]
    pub fn at(&self, slot: Slot) -> Option<I> {
        self.bound.get(&slot).copied()
    }

    /// 0 番の描く先の他に、書く先が結び付いているか。
    ///
    /// # 契約
    /// - 後: 1 番より後の描く先か、順番の無い見え方があれば真 @test(sake::guests d3d11draw::the_default_host_matches_windows)
    #[must_use]
    pub fn several_outputs(&self) -> bool {
        self.bound.keys().any(|slot| matches!(slot, Slot::Target(1..) | Slot::OutputView(_)))
    }

    /// 結び付けた全ての物。
    #[must_use]
    pub fn all(&self) -> Vec<I> {
        self.bound.values().copied().collect()
    }

    /// 描く先と深さ (`drawn`) か、描く先と並べる順番の無い見え方の、今の口と物。
    ///
    /// # 契約
    /// - 後: 口の順の並び @test(sake::guests d3d11views::the_default_host_matches_windows)
    fn outputs_of(&self, drawn: bool) -> Vec<(Slot, I)> {
        let mut found = Vec::new();
        for (slot, id) in &self.bound {
            if if drawn { matches!(slot, Slot::Target(_) | Slot::Depth) } else { matches!(slot, Slot::OutputView(_)) } {
                found.push((*slot, *id));
            }
        }
        found
    }

    /// 資源 `id` を直に結び付けた口のうち、`pick` の選んだ口。
    ///
    /// # 契約
    /// - 後: 口の並び @test(sake::guests d3d11slots::the_default_host_matches_windows)
    fn holding<F: Fn(Slot) -> bool>(&self, id: I, pick: F) -> Vec<Slot> {
        let mut found = Vec::new();
        for (slot, other) in &self.bound {
            if *other == id && pick(*slot) {
                found.push(*slot);
            }
        }
        found
    }

    /// 口 `slot` の物を `new` に替える。
    ///
    /// # 契約
    /// - 後: 口が `new` で、返す参照の動きは、同じ物なら空 @test(sake::guests d3d11use::the_default_host_matches_windows)
    pub fn exchange(&mut self, slot: Slot, new: Option<I>) -> Exchange<I> {
        let old = match new {
            Some(new) => self.bound.insert(slot, new),
            None => self.bound.remove(&slot),
        };
        if old == new { Exchange { held: None, released: None } } else { Exchange { held: new, released: old } }
    }

    /// 資源 `resource` を見る見え方の口。
    ///
    /// # 契約
    /// - 後: 口の順の並び @test(sake::guests d3d11swap::the_default_host_matches_windows)
    #[must_use]
    pub fn seeing<'a, F: Fn(I) -> Option<&'a View<I>>>(&self, seen: F, resource: I) -> Vec<Slot> where I: 'a {
        let mut found = Vec::new();
        for (slot, id) in &self.bound {
            if let Some(view) = seen(*id) && view.resource == resource {
                found.push(*slot);
            }
        }
        found
    }

    /// 見え方 `view` と重なる番を見る、`pick` の選んだ口。
    ///
    /// # 契約
    /// - 後: 重なる見え方の口の並び @test(sake::guests d3d11use::the_default_host_matches_windows)
    fn overlapping<'a, F: Fn(I) -> Option<&'a View<I>>>(&self, seen: F, view: &View<I>, pick: fn(Slot) -> bool) -> Vec<Slot> where I: 'a {
        let mut found = Vec::new();
        for (slot, id) in &self.bound {
            if let Some(other) = seen(*id) && pick(*slot) && other.overlaps(view) {
                found.push(*slot);
            }
        }
        found
    }

    /// 見え方 `view` を、シェーダの資源の口に入れられるか。
    ///
    /// # 契約
    /// - 後: 重なる番を見る書く口が無ければ真 @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11views::the_default_host_matches_windows)
    #[must_use]
    pub fn readable<'a, F: Fn(I) -> Option<&'a View<I>>>(&self, seen: F, view: &View<I>) -> bool where I: 'a {
        self.overlapping(seen, view, written).is_empty()
    }

    /// 流し出す先に結び付いたバッファか。
    ///
    /// # 契約
    /// - 後: 流し出す先の口のどれかが `id` なら真 @test(sake::guests d3d11slots::the_default_host_matches_windows)
    #[must_use]
    pub fn streamed(&self, id: I) -> bool {
        !self.holding(id, |slot| matches!(slot, Slot::Stream(_))).is_empty()
    }

    /// 流し出す先を `new` にするときの、口の替え方。空にする頂点と番号の口の語は、ここで 0 に戻す。
    ///
    /// # 契約
    /// - 前: `new` に同じバッファが二度無い @caller
    /// - 後: 同じバッファの頂点と番号の口を空にしてから、渡さない口も含めた四つの口を替える @test(sake::guests d3d11slots::the_default_host_matches_windows)
    pub fn stream(&mut self, new: &[Option<I>]) -> Vec<Change<I>> {
        let mut changes = Vec::new();
        for id in new.iter().flatten() {
            for slot in self.holding(*id, |slot| matches!(slot, Slot::Vertex(_) | Slot::Index)) {
                if let Slot::Vertex(at) = slot {
                    self.vertices.remove(&at);
                } else {
                    self.index = [0; 2];
                }
                changes.push((slot, None));
            }
        }
        changes.extend((0..STREAMS).map(Slot::Stream).zip(new.iter().copied().chain(core::iter::repeat(None))));
        changes
    }

    /// 計算の段の、順番の無い見え方 `views` を結び付けるときの、口の替え方。
    ///
    /// # 契約
    /// - 後: 渡した口と、同じ画素を見る読む口と書く口を空にすること。同じ画素を見る二つがあれば空 @test(sake::guests d3d11views::the_default_host_matches_windows)
    #[must_use]
    pub fn compute<'a, F: Fn(I) -> Option<&'a View<I>>>(&self, seen: F, views: Vec<(u32, Option<Seen<I>>)>) -> Vec<Change<I>> where I: 'a {
        let slots: Vec<_> = views.into_iter().map(|(slot, view)| (Slot::ComputeView(slot), view)).collect();
        self.place(seen, &slots, |slot| matches!(slot, Slot::Resource(..)) || written(slot))
    }

    /// 口の並び `slots` を結び付け、同じ画素を見る、`pick` の選んだ口を空にするときの、口の替え方。
    ///
    /// # 契約
    /// - 後: 空にする口、渡した口の順。渡した中に同じ画素を見る二つがあれば空 @test(sake::guests d3d11views::the_default_host_matches_windows)
    fn place<'a, F: Fn(I) -> Option<&'a View<I>>>(&self, seen: F, slots: &[(Slot, Option<Seen<I>>)], pick: fn(Slot) -> bool) -> Vec<Change<I>> where I: 'a {
        let new: Vec<View<I>> = slots.iter().filter_map(|(_, found)| found.map(|(_, view)| view)).collect();
        if doubled(&new) {
            return Vec::new();
        }
        let emptied = new.iter().flat_map(|view| self.overlapping(&seen, view, pick)).map(|slot| (slot, None));
        emptied.chain(slots.iter().map(|(slot, found)| (*slot, found.map(|(id, _)| id)))).collect()
    }

    /// 描く先と深さ `drawn` (`None` なら残す) と、順番の無い見え方 `views` (`None` なら残す) を結び付けるときの、口の替え方。
    ///
    /// # 契約
    /// - 拒む: 残す口と新しい口が同じ番か同じ画素を使うか、見え方が描く先の番の途中で終わるなら `Shared`、残す口に見え方が無ければ `Lost`
    /// - 後: 描く先の口・深さの口・見え方の口が渡した物 (残りは空)。見え方と番の重なる描く先の口は空。同じ画素を見る二つがあれば何も変えない。同じ画素を読む口と、計算の段の書く口は空になる @test(sake::guests d3d11views::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 口と物の組はどれでも (重なりはここで確かめる)
    ///
    /// # Errors
    /// 測っていない重なり方と、見え方でない物の付いた口。
    pub fn output<'a, F: Fn(I) -> Option<&'a View<I>>>(&self, seen: F, drawn: Option<Targets<I>>, views: Option<Vec<(u32, Option<Seen<I>>)>>) -> Result<Vec<Change<I>>, Clash> where I: 'a {
        let kept = match (&drawn, &views) {
            (None, None) => return Ok(Vec::new()),
            (Some(_), Some(_)) => Vec::new(),
            (None, Some(_)) | (Some(_), None) => self.outputs_of(drawn.is_none()),
        };
        let mut slots = Vec::new();
        let first = views.iter().flatten().map(|(slot, _)| *slot).min().unwrap_or(VIEWS);
        let end = views.iter().flatten().map(|(slot, _)| slot.saturating_add(1)).max().unwrap_or(VIEWS);
        if let Some(Targets { slots: targets, depth, count }) = drawn {
            if first < count && end < count {
                return Err(Clash::Shared);
            }
            slots.extend((0..TARGETS).zip(targets.into_iter().chain(core::iter::repeat(None))).map(|(at, found)| (Slot::Target(at), found.filter(|_| at < first))));
            slots.push((Slot::Depth, depth));
        }
        if let Some(views) = views {
            slots.extend(self.outputs_of(false).into_iter().map(|(slot, _)| (slot, None)));
            slots.extend(views.into_iter().map(|(slot, found)| (Slot::OutputView(slot), found)));
        }
        let mut together: Vec<View<I>> = Vec::new();
        for (slot, (_, view)) in slots.iter().filter_map(|(slot, found)| Some((slot, found.as_ref()?))) {
            if kept.iter().any(|(old, _)| old.shared_place() == slot.shared_place()) {
                return Err(Clash::Shared);
            }
            together.push(*view);
        }
        if !kept.is_empty() {
            for (_, id) in &kept {
                together.push(*seen(*id).ok_or(Clash::Lost)?);
            }
            if doubled(&together) {
                return Err(Clash::Shared);
            }
        }
        Ok(self.place(seen, &slots, |slot| matches!(slot, Slot::Resource(..) | Slot::ComputeView(_))))
    }
}

#[cfg(test)]
mod tests;
