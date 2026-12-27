//! 文脈の口に結び付けた物と、結び付けるときに空にする口。
//!
//! 同じ番を書く口と読む口の両方には結び付けない。書く口に入れると、重なる番を見る読む口が空になり、書く口の見る番は読む口に入らない。
//! 実機は資源ごとに書く口の数を数え、0 の資源の書く口は調べない。断った計算の段の呼び出しは数を戻さないので、その後は重なりが残る
//! ([`Pipeline::lost`])。
//! 物は番号 `I` で持ち、番号の見え方は呼ぶ側の閉包が答える。

use super::resource::Subresource;
use sake_num::{Absent, OrAbsent as _};
use super::dxbc::Stage;
use super::resource::{Resource, Shape};
use super::view::View;
use sake_save::Save;
use sake_ordered::{BTreeMap, BTreeSet};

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
pub const fn fits(range: [u32; 2]) -> bool {
    let [first, count] = range;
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

/// 書く口に見え方が無い (内部の不変条件の違反)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unseen;

/// 書く口の並びを結び付けた答え。
#[must_use = "口を替えるか、断ったことを数えないと、後の重なりの調べ方が実機と違う"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placed<I> {
    /// この順に口を替える。
    Changes(Vec<Change<I>>),
    /// 渡した中に同じ番を見る二つがあり、口は替えない。資源の数え落としを [`Pipeline::lose`] へ渡す。
    Refused(Vec<I>),
}

/// 描く先と深さの組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// 一緒に結び付けられる。
    Together,
    /// 次元か寸法、枚か標本の数が違う (実機は何も変えない)。
    Differ,
    /// 書くのを止めた深さがある (測っていない)。
    ReadOnly,
}

/// 描く先と深さの見え方と資源 `parts` が、一緒に結び付けられるか。
///
/// # 契約
/// - 拒む: 見え方の番が資源に無ければ `None`
/// - 後: 次元と寸法と枚と標本の数、書くのを止めた深さの順に調べた最初の理由 @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11clash::the_default_host_matches_windows) @test(sake::guests d3d11lines::the_default_host_matches_windows) @test(sake::guests d3d11buffers::the_default_host_matches_windows)
///
/// 篩型で絞らない: 見え方の並びはどれでも (比べるだけ)
#[must_use]
pub fn fit<I: Copy + PartialEq, M>(parts: &[(View<I>, &Resource<M>)]) -> Option<Fit> {
    let mut sizes = Vec::new();
    for (view, resource) in parts {
        let part = resource.at(Subresource { level: view.range.mips.0, slice: 0 })?;
        let ([width, height, _], layers) = (part.level.size, view.range.slices.1);
        // バッファの幅は見える要素の数。
        let (width, layers) = if resource.shape == Shape::Buffer { (layers, 1) } else { (width, layers) };
        sizes.push((resource.shape, width, height, layers, resource.samples));
    }
    Some(if sizes.iter().zip(sizes.iter().skip(1)).any(|(one, other)| one != other) {
        Fit::Differ
    } else if parts.iter().any(|(view, _)| view.read_only()) {
        Fit::ReadOnly
    } else {
        Fit::Together
    })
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
    /// 資源ごとの、書く口の数の数え落とし。実機は断った計算の段の呼び出しで数を減らしたまま戻さず、口を空にしても直さない。
    #[save(13, absent = BTreeMap::new())]
    lost: BTreeMap<I, u32>,
    /// この状態を持つ状態の物 (ID3DDeviceContextState)。まだ一度も入れ替えていなければ無い。
    #[save(14, absent = None)]
    pub state: Option<I>,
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
            lost: BTreeMap::new(),
            state: None,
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

    /// 物の付いた書く口と、その見え方。
    ///
    /// # 契約
    /// - 拒む: 見え方でない物の付いた書く口があれば `Unseen`
    /// - 後: 口の順の並び @test(sake::guests d3d11clash::the_default_host_matches_windows)
    fn writing<'a, F: Fn(I) -> Option<&'a View<I>>>(&self, seen: F) -> Result<Vec<(Slot, View<I>)>, Unseen> where I: 'a {
        let mut found = Vec::new();
        for (slot, id) in &self.bound {
            if written(*slot) {
                found.push((*slot, *seen(*id).ok_or(Unseen)?));
            }
        }
        Ok(found)
    }

    /// 書く口の見え方が `writing` のとき、実機が資源 `resource` の重なりを調べるか。
    ///
    /// # 契約
    /// - 後: 資源を見る書く口の数が、数え落とした数と違えば真 @test(sake::guests d3d11random::the_default_host_matches_windows)
    fn watched(&self, writing: &[(Slot, View<I>)], resource: I) -> bool {
        let mut count = 0u32;
        for (_, view) in writing {
            if view.resource == resource {
                count = count.saturating_add(1);
            }
        }
        count != self.lost.get(&resource).copied().absent(Absent::Unset, 0)
    }

    /// 見え方 `view` を、シェーダの資源の口に入れられるか。
    ///
    /// # 契約
    /// - 拒む: 見え方でない物の付いた書く口があれば `Unseen`
    /// - 後: 重なる番を見る書く口が無いか、実機が調べなければ真 @test(sake::guests d3d11use::the_default_host_matches_windows) @test(sake::guests d3d11random::the_default_host_matches_windows)
    ///
    /// # Errors
    /// 見え方でない物の付いた書く口。
    pub fn readable<'a, F: Fn(I) -> Option<&'a View<I>>>(&self, seen: F, view: &View<I>) -> Result<bool, Unseen> where I: 'a {
        let writing = self.writing(seen)?;
        Ok(!self.watched(&writing, view.resource) || !writing.iter().any(|(_, other)| other.overlaps(view)))
    }

    /// 断った呼び出しの数え落とし `resources` を足す。
    ///
    /// # 契約
    /// - 後: 並びに出た回数だけ、その資源の数え落としが増える @test(sake::guests d3d11random::the_default_host_matches_windows)
    pub fn lose(&mut self, resources: Vec<I>) {
        for resource in resources {
            let lost = self.lost.entry(resource).or_default();
            *lost = lost.saturating_add(1);
        }
    }

    /// 全ての口を空にして状態を初めに戻し、結び付いていた物を返す。
    ///
    /// # 契約
    /// - 後: 作ったばかりの文脈と同じ状態。書く口の数え落としと、バッファの付いた最後の口より後の頂点の口の歩幅とずれは残る @test(sake::guests d3d11random::the_default_host_matches_windows) @test(sake::guests d3d11clash::the_default_host_matches_windows)
    #[must_use = "手放さないと、使わない物が残る"]
    pub fn clear(&mut self) -> Vec<I> {
        let state = self.state.take();
        let (lost, mut vertices) = (core::mem::take(&mut self.lost), core::mem::take(&mut self.vertices));
        vertices.retain(|at, _| !self.bound.keys().any(|slot| matches!(slot, Slot::Vertex(bound) if bound >= at)));
        core::mem::replace(self, Pipeline { vertices, lost, state, ..Pipeline::default() }).bound.into_values().collect()
    }

    /// 状態の中身を `other` と入れ替える。始めた問い合わせと書く口の数え落としは文脈のものなので残す。
    ///
    /// # 契約
    /// - 後: 結び付けと値は入れ替わり、`counting` と `lost` は元の側に残る。`state` は入れ替わる @test(sake::guests d3d11ctxstate::the_default_host_matches_windows) @test(tests::swapping_keeps_what_belongs_to_the_context)
    pub const fn swap_state(&mut self, other: &mut Pipeline<I>) {
        core::mem::swap(self, other);
        core::mem::swap(&mut self.counting, &mut other.counting);
        core::mem::swap(&mut self.lost, &mut other.lost);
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
    /// - 拒む: 見え方でない物の付いた書く口があれば `Unseen`
    /// - 後: [`Pipeline::place`] の答え。断れば、渡した口の付けていた資源を数え落とす @test(sake::guests d3d11views::the_default_host_matches_windows) @test(sake::guests d3d11clash::the_default_host_matches_windows)
    ///
    /// # Errors
    /// 見え方でない物の付いた書く口。
    pub fn compute<'a, F: Fn(I) -> Option<&'a View<I>>>(&self, seen: F, views: Vec<(u32, Option<Seen<I>>)>) -> Result<Placed<I>, Unseen> where I: 'a {
        let slots: Vec<_> = views.into_iter().map(|(slot, view)| (Slot::ComputeView(slot), view)).collect();
        self.place(seen, &slots)
    }

    /// 書く口の並び `slots` を結び付けるときの、口の替え方。
    ///
    /// 渡した口を全て空にしたと数えてから、並びの順に入れる。調べる資源なら、先に入れた見え方と重なれば断り、渡していない書く口の
    /// 重なりは空にする (数から引くのは終わりにまとめて)。重なる読む口はいつも空にする。
    ///
    /// # 契約
    /// - 拒む: 見え方でない物の付いた書く口があれば `Unseen`
    /// - 後: 空にする口、渡した口の順。断れば、渡した口に付いていた見え方の資源 @test(sake::guests d3d11views::the_default_host_matches_windows) @test(sake::guests d3d11random::the_default_host_matches_windows)
    fn place<'a, F: Fn(I) -> Option<&'a View<I>>>(&self, seen: F, slots: &[(Slot, Option<Seen<I>>)]) -> Result<Placed<I>, Unseen> where I: 'a {
        let (replaced, mut writing): (Vec<_>, Vec<_>) = self.writing(&seen)?.into_iter().partition(|(slot, _)| slots.iter().any(|(given, _)| given == slot));
        let mut changes = Vec::new();
        for (given, view) in slots.iter().filter_map(|(slot, given)| Some((*slot, given.as_ref()?.1))) {
            if self.watched(&writing, view.resource) {
                for (slot, _) in writing.iter().filter(|(_, other)| other.overlaps(&view)) {
                    if slots.iter().any(|(given, _)| given == slot) {
                        return Ok(Placed::Refused(replaced.into_iter().map(|(_, view)| view.resource).collect()));
                    }
                    changes.push((*slot, None));
                }
            }
            for (slot, id) in &self.bound {
                if let Some(other) = seen(*id) && matches!(slot, Slot::Resource(..)) && other.overlaps(&view) {
                    changes.push((*slot, None));
                }
            }
            writing.push((given, view));
        }
        changes.extend(slots.iter().map(|(slot, given)| (*slot, given.map(|(id, _)| id))));
        Ok(Placed::Changes(changes))
    }

    /// 描く先と深さ `drawn` (`None` なら残す) と、順番の無い見え方 `views` (`None` なら残す) を結び付けるときの、口の替え方。
    ///
    /// 描く先と見え方は口の番号を分け合う。見え方を渡せば、その初めの番号から後の描く先は空になる。見え方を残して描く先を渡せば、
    /// 描く先の数より前の番号の見え方は空になる。
    ///
    /// # 契約
    /// - 拒む: 見え方でない物の付いた書く口があれば `Unseen`
    /// - 後: [`Pipeline::place`] の答え。断っても数え落とさない @test(sake::guests d3d11views::the_default_host_matches_windows) @test(sake::guests d3d11clash::the_default_host_matches_windows) @test(sake::guests d3d11random::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 口と物の組はどれでも (重なりはここで確かめる)
    ///
    /// # Errors
    /// 見え方でない物の付いた書く口。
    pub fn output<'a, F: Fn(I) -> Option<&'a View<I>>>(&self, seen: F, drawn: Option<Targets<I>>, views: Option<Vec<(u32, Option<Seen<I>>)>>) -> Result<Placed<I>, Unseen> where I: 'a {
        let first = views.iter().flatten().map(|(slot, _)| *slot).min().absent(Absent::Empty, VIEWS);
        // 空にする見え方の口の終わり。
        let end = if views.is_some() { VIEWS } else { drawn.as_ref().map(|drawn| drawn.count).absent(Absent::Omitted, 0) };
        let mut slots = Vec::new();
        if let Some(Targets { slots: targets, depth, .. }) = drawn {
            slots.extend((0..TARGETS).zip(targets.into_iter().chain(core::iter::repeat(None))).map(|(at, found)| (Slot::Target(at), found.filter(|_| at < first))));
            slots.push((Slot::Depth, depth));
        } else {
            slots.extend((first..TARGETS).map(|at| (Slot::Target(at), None)));
        }
        let given = views.absent_default(Absent::Omitted);
        for slot in self.bound.keys() {
            if let Slot::OutputView(at) = slot && *at < end && !given.iter().any(|(slot, _)| slot == at) {
                slots.push((*slot, None));
            }
        }
        slots.extend(given.into_iter().map(|(slot, found)| (Slot::OutputView(slot), found)));
        Ok(match self.place(seen, &slots)? {
            Placed::Refused(_) => Placed::Refused(Vec::new()),
            changes @ Placed::Changes(_) => changes,
        })
    }
}

#[cfg(test)]
mod tests;
