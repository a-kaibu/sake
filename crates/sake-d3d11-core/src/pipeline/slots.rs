//! 結び付けた口の操作。
use smallvec::SmallVec;
use super::Changed;
use super::*;

/// 書く口とその見え方の列。
type Bound<I> = SmallVec<[(Slot, View<I>); 8]>;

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

    /// 描画の段の、順番の無い見え方が結び付いているか。
    ///
    /// # 契約
    /// - 後: 順番の無い見え方があれば真 @test(sake::guests d3d11views::the_default_host_matches_windows)
    #[must_use]
    pub fn writes_views(&self) -> bool {
        self.bound.keys().any(|slot| matches!(slot, Slot::OutputView(_)))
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

    /// 資源 `resource` か、それを見る見え方の付いた口。
    ///
    /// # 契約
    /// - 後: 口の順の並び @test(sake::guests d3d11swap::the_default_host_matches_windows) @test(sake::guests d3d11keyedbind::the_default_host_matches_windows)
    #[must_use]
    pub fn seeing<'a, F: Fn(I) -> Option<&'a View<I>>>(&self, seen: F, resource: I) -> Vec<Slot> where I: 'a {
        let mut found = Vec::new();
        for (slot, id) in &self.bound {
            if *id == resource || seen(*id).is_some_and(|view| view.resource == resource) {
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
    fn writing<'a, F: Fn(I) -> Option<&'a View<I>>>(&self, seen: F) -> Result<Bound<I>, Unseen> where I: 'a {
        let mut found = SmallVec::new();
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

    /// 物の付いた口と、その物。
    #[must_use]
    pub fn bound(&self) -> Vec<(Slot, I)> {
        self.bound.iter().map(|(slot, id)| (*slot, *id)).collect()
    }

    /// 描く先・深さ・順番の無い見え方・流し出す先のどれも付いていないか。
    ///
    /// # 契約
    /// - 後: 書く先の口が全て空なら真 @test(tests::a_pipeline_writes_only_through_its_outputs)
    #[must_use]
    pub fn writes_nothing(&self) -> bool {
        !self.bound.keys().any(|slot| matches!(slot, Slot::Target(_) | Slot::Depth | Slot::OutputView(_) | Slot::Stream(_)))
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
        let (replaced, mut writing): (Bound<I>, Bound<I>) = self.writing(&seen)?.into_iter().partition(|(slot, _)| slots.iter().any(|(given, _)| given == slot));
        let mut changes = Changed::new();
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
    /// # Errors
    /// 見え方でない物の付いた書く口。
    pub fn output<'a, F: Fn(I) -> Option<&'a View<I>>>(&self, seen: F, drawn: Option<Targets<I>>, views: Option<Vec<(u32, Option<Seen<I>>)>>) -> Result<Placed<I>, Unseen> where I: 'a {
        let first = views.iter().flatten().map(|(slot, _)| *slot).min().absent(Absent::Empty, VIEWS);
        // 空にする見え方の口の終わり。
        let end = if views.is_some() { VIEWS } else { drawn.as_ref().map(|drawn| drawn.count).absent(Absent::Omitted, 0) };
        let mut slots: SmallVec<[(Slot, Option<Seen<I>>); 16]> = SmallVec::new();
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
