//! オブジェクトの表と、参照の数え方と、要らなくなったオブジェクトを消す順。
//!
//! 見せる参照は、ゲストに数を答える参照である。0 から 1 になると持ち主の見せる参照を一つ取り、0 に戻ると返す。内の参照は、文脈に
//! 結び付けた物や見え方の資源のように、数に現れずに相手を残す。どちらの参照も無くなると消える。
//!
//! ここは表だけを変え、ゲストのメモリには触れない。消えた物は [`Cleanup`] の値で受け取り、`sake-dxgi` が順に返す。

use super::faces::Face;
use super::private::Private;
use sake_save::Save;
use sake_ordered::BTreeMap;

/// オブジェクトの番号。ゲストのポインタではない (面が幾つもあるので)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct Id(u32);

/// オブジェクトの種類。
pub trait Kind {
    /// 自分の状態の中で内の参照を一つずつ持つ物。
    fn holding(&self) -> Vec<Id>;
}

/// 一つのオブジェクト。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Object<K> {
    /// 見せる参照の数。
    #[save(1)]
    refs: u32,
    /// 内の参照の数 (文脈の結び付き・見え方の資源・装置の文脈)。
    #[save(2)]
    holds: u32,
    /// 見せる参照がある間、見せる参照を持つ相手 (二つ持てば二度並べる)。
    #[save(3)]
    parents: Vec<Id>,
    /// 生きている間、内の参照を持つ相手。
    #[save(4)]
    held: Vec<Id>,
    /// 今ある面の番地。
    #[save(5)]
    faces: BTreeMap<Face, u32>,
    /// 付けたデータ。
    #[save(6)]
    pub private: Private,
    /// 種類と状態。
    #[save(7)]
    pub kind: K,
    /// IDXGIDevice::OfferResources で手放したまま、まだ取り戻していないか。
    #[save(8, absent = false)]
    offered: bool,
}

impl<K> Object<K> {
    /// ゲストが参照を持っているか。
    ///
    /// # 契約
    /// - 後: 見せる参照が 0 でなければ真 @test(sake::guests d3d11swap::the_default_host_matches_windows)
    #[must_use]
    pub const fn visible(&self) -> bool {
        self.refs != 0
    }

    /// 面 `face` をゲストに見せた番地。
    #[must_use]
    pub fn shown(&self, face: Face) -> Option<u32> {
        self.faces.get(&face).copied()
    }

    /// 見せる参照を持つ相手。
    #[must_use]
    pub fn parents(&self) -> &[Id] {
        &self.parents
    }

    /// 生きている間、内の参照を持つ相手。
    #[must_use]
    pub fn held(&self) -> &[Id] {
        &self.held
    }
}

/// オブジェクトの表。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Objects<K> {
    /// 番号からオブジェクトへ。
    #[save(1)]
    all: BTreeMap<Id, Object<K>>,
    /// 面の番地からオブジェクトの番号へ。
    #[save(2)]
    faces: BTreeMap<u32, Id>,
    /// 次に渡す番号。
    #[save(3)]
    next: u32,
}

impl<K> Default for Objects<K> {
    fn default() -> Self {
        Objects { all: BTreeMap::new(), faces: BTreeMap::new(), next: 0 }
    }
}

/// 数えられない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 表に無い番号。
    Missing,
    /// 数か番号があふれる。
    Full,
    /// 内の参照の無いオブジェクトの、内の参照を手放した。
    NotHeld,
}

/// 消えたオブジェクトの残したもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Remains<K> {
    /// 返す COM の区画。
    Faces(Vec<u32>),
    /// 種類と状態。区画と、持っていた内の参照は、もう手放した。
    Gone {
        /// 種類と状態。
        kind: K,
        /// 参照を一つずつ手放す、付いていたゲストのオブジェクト。
        guests: Vec<u32>,
        /// 生きている間持っていた相手のどれかが、手放しても残ったか。
        outlived: bool,
    },
}

/// 消えたオブジェクトの残したものの、片付ける順の並び。
#[must_use = "片付けないとゲストのメモリが残る"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cleanup<K>(Vec<Remains<K>>);

impl<K> Cleanup<K> {
    /// 片付ける順の並び。
    #[must_use]
    pub fn into_order(self) -> Vec<Remains<K>> {
        self.0
    }
}

/// 見せる参照を一つ手放した後の数と、することの組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lowered {
    /// 残る参照の数 (0 でない)。
    Left(u32),
    /// 見せる参照が無くなったが、内の参照が残る。
    Hidden,
    /// どちらの参照も無い。
    Gone,
}

/// オブジェクトの参照の数。
#[derive(Clone, Copy, Debug)]
pub struct Counts {
    /// 見せる参照。
    pub refs: u32,
    /// 内の参照。
    pub holds: u32,
}

/// 参照の数 `counts` から、見せる参照を一つ手放す。
///
/// # 契約
/// - 後: 残る数、0 になれば内の参照があるかどうか (0 は 0 のまま) @kani(dxgi_released_references)
///
/// 篩型で絞らない: 数はどの値でも (引くだけ)
#[must_use]
pub const fn lower(counts: Counts) -> Lowered {
    match (counts.refs.saturating_sub(1), counts.holds) {
        (0, 0) => Lowered::Gone,
        (0, _) => Lowered::Hidden,
        (left, _) => Lowered::Left(left),
    }
}

impl<K: Kind> Objects<K> {
    /// 面の番地 `this` のオブジェクトの番号。
    #[must_use]
    pub fn id(&self, this: u32) -> Option<Id> {
        self.faces.get(&this).copied()
    }

    /// 番号 `id` のオブジェクト。
    #[must_use]
    pub fn get(&self, id: Id) -> Option<&Object<K>> {
        self.all.get(&id)
    }

    /// [`Objects::get`] の書き換えられる形。
    #[must_use]
    pub fn get_mut(&mut self, id: Id) -> Option<&mut Object<K>> {
        self.all.get_mut(&id)
    }

    /// `pick` の選ぶ、番号の一番小さいオブジェクト。
    ///
    /// # 契約
    /// - 後: 選ぶ物が無ければ `None` @test(tests::the_first_picked_object_is_found)
    pub fn find(&self, pick: impl Fn(&Object<K>) -> bool) -> Option<Id> {
        for (id, object) in &self.all {
            if pick(object) {
                return Some(*id);
            }
        }
        None
    }

    /// `id` から最初の持ち主をたどり、`pick` の選ぶ種類の最初のオブジェクト (自分も入る)。
    ///
    /// # 契約
    /// - 拒む: 持ち主が尽きるまでに無ければ `None`
    /// - 後: たどった順で最初の番号 @test(sake::guests d3d11swap::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub fn above<F: Fn(&K) -> bool>(&self, id: Id, pick: F) -> Option<Id> {
        let mut owner = id;
        loop {
            let object = self.get(owner)?;
            if pick(&object.kind) {
                return Some(owner);
            }
            owner = *object.parents.first()?;
        }
    }

    /// 見せる参照 0 の新しいオブジェクトを置く。`held` の内の参照を一つずつ取る。
    ///
    /// # 契約
    /// - 拒む: 相手が無ければ `Missing`、番号か数が尽きれば `Full`
    /// - 後: `parents` は、見せる参照が増えたときに数える @test(tests::every_reference_has_a_holder)
    /// - 変える: self
    /// - 失敗: 変えうる self — 相手の幾つかの内の参照を増やした後で止まる
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    ///
    /// # Errors
    /// 上の拒む場合。
    #[flux_rs::spec(fn(&mut Self, K, Vec<Id>, Vec<Id>) -> Result<Id, Refused>)]
    pub fn place(&mut self, kind: K, parents: Vec<Id>, held: Vec<Id>) -> Result<Id, Refused> {
        let id = Id(self.next);
        let next = self.next.checked_add(1).ok_or(Refused::Full)?;
        for other in &held {
            self.hold(*other)?;
        }
        self.next = next;
        self.all.insert(id, Object { refs: 0, holds: 0, parents, held, faces: BTreeMap::new(), private: Private::default(), kind, offered: false });
        Ok(id)
    }

    /// オブジェクト `id` の面 `face` を、番地 `addr` でゲストに見せる。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが無ければ `Missing`
    /// - 後: 番地からオブジェクトを引ける @test(tests::every_reference_has_a_holder)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (覚えるだけ)
    ///
    /// # Errors
    /// 上の拒む場合。
    #[flux_rs::spec(fn(&mut Self, Id, Face, u32) -> Result<(), Refused>)]
    pub fn show(&mut self, id: Id, face: Face, addr: u32) -> Result<(), Refused> {
        self.get_mut(id).ok_or(Refused::Missing)?.faces.insert(face, addr);
        self.faces.insert(addr, id);
        Ok(())
    }

    /// `ids` を全て、手放した (`offered`) か、取り戻した状態にする。既にその状態の物があれば、何も変えずに偽。
    ///
    /// # 契約
    /// - 拒む: 無いオブジェクトがあれば `Missing`
    /// - 後: 真なら全てが `offered` で、偽なら何も変わらない @test(sake::guests dxginotify::the_default_host_matches_windows) @test(tests::resources_are_offered_together)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    ///
    /// # Errors
    /// 上の拒む場合。
    #[flux_rs::spec(fn(&mut Self, &[Id], bool) -> Result<bool, Refused>)]
    pub fn offer(&mut self, ids: &[Id], offered: bool) -> Result<bool, Refused> {
        let mut changes = true;
        for id in ids {
            changes &= self.get(*id).ok_or(Refused::Missing)?.offered != offered;
        }
        if changes {
            for id in ids {
                self.get_mut(*id).ok_or(Refused::Missing)?.offered = offered;
            }
        }
        Ok(changes)
    }

    /// 見せる参照を一つ増やし、増やした後の数を返す。0 からなら持ち主の見せる参照も増やす。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが無ければ `Missing`、数があふれれば `Full`
    /// - 後: 増やした後の数 @test(sake::guests d3d11use::the_default_host_matches_windows) @test(tests::every_reference_has_a_holder)
    /// - 変える: self
    /// - 失敗: 変えうる self — 自分の数を増やした後で、持ち主の数があふれる
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    ///
    /// # Errors
    /// 上の拒む場合。
    #[flux_rs::spec(fn(&mut Self, Id) -> Result<u32, Refused>)]
    pub fn retain(&mut self, id: Id) -> Result<u32, Refused> {
        let object = self.get_mut(id).ok_or(Refused::Missing)?;
        object.refs = object.refs.checked_add(1).ok_or(Refused::Full)?;
        let refs = object.refs;
        if refs == 1 {
            for parent in object.parents.clone() {
                self.retain(parent)?;
            }
        }
        Ok(refs)
    }

    /// 内の参照を一つ増やす。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが無ければ `Missing`、数があふれれば `Full`
    /// - 後: 内の参照が一つ増えた @test(tests::every_reference_has_a_holder)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    ///
    /// # Errors
    /// 上の拒む場合。
    #[flux_rs::spec(fn(&mut Self, Id) -> Result<(), Refused>)]
    pub fn hold(&mut self, id: Id) -> Result<(), Refused> {
        let object = self.get_mut(id).ok_or(Refused::Missing)?;
        object.holds = object.holds.checked_add(1).ok_or(Refused::Full)?;
        Ok(())
    }

    /// オブジェクト `id` に、生きている間 `other` の内の参照を一つ持たせる。
    ///
    /// # 契約
    /// - 拒む: どちらかのオブジェクトが無ければ `Missing`、数があふれれば `Full`
    /// - 後: 持つ相手の最後が `other` @test(tests::every_reference_has_a_holder)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    ///
    /// # Errors
    /// 上の拒む場合。
    #[flux_rs::spec(fn(&mut Self, Id, Id) -> Result<(), Refused>)]
    pub fn keep(&mut self, id: Id, other: Id) -> Result<(), Refused> {
        if !self.all.contains_key(&id) {
            return Err(Refused::Missing);
        }
        self.hold(other)?;
        self.get_mut(id).ok_or(Refused::Missing)?.held.push(other);
        Ok(())
    }

    /// オブジェクト `id` が内に持つ物を `new` だけに替え、前の物の内の参照を手放す。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが無ければ `Missing`、数があふれれば `Full`
    /// - 後: 持つ相手は `new` だけ。前の物は、他に参照が無ければ消えた @test(sake::guests d3d11swap::the_default_host_matches_windows) @test(tests::every_reference_has_a_holder)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の物の幾つかを手放した後で止まる
    /// - 順序: 新しい物を持ってから前の物を手放す
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    ///
    /// # Errors
    /// 上の拒む場合。
    #[flux_rs::spec(fn(&mut Self, Id, Id) -> Result<Cleanup<K>, Refused>)]
    pub fn exchange(&mut self, id: Id, new: Id) -> Result<Cleanup<K>, Refused> {
        if !self.all.contains_key(&id) {
            return Err(Refused::Missing);
        }
        self.hold(new)?;
        let old = core::mem::replace(&mut self.get_mut(id).ok_or(Refused::Missing)?.held, vec![new]);
        let mut remains = Vec::new();
        for other in old {
            self.loosen(other, &mut remains)?;
        }
        Ok(Cleanup(remains))
    }

    /// 見せる参照を一つ手放し、残る数と、消えたものを返す。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが無ければ `Missing`
    /// - 後: 0 になれば、内の参照が無ければ消え、その後で持ち主の見せる参照を返す @test(sake::guests d3d11use::the_default_host_matches_windows) @test(tests::every_reference_has_a_holder)
    /// - 変える: self
    /// - 失敗: 変えうる self — 幾つかを消した後で止まる
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    ///
    /// # Errors
    /// 上の拒む場合。
    #[flux_rs::spec(fn(&mut Self, Id) -> Result<(u32, Cleanup<K>), Refused>)]
    pub fn release(&mut self, id: Id) -> Result<(u32, Cleanup<K>), Refused> {
        let mut remains = Vec::new();
        let left = self.drop_one(id, &mut remains)?;
        Ok((left, Cleanup(remains)))
    }

    /// 内の参照を一つ手放し、消えたものを返す。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが無ければ `Missing`、内の参照が無ければ `NotHeld`
    /// - 後: どちらの参照も無くなれば消えた @test(sake::guests d3d11use::the_default_host_matches_windows) @test(tests::every_reference_has_a_holder)
    /// - 変える: self
    /// - 失敗: 変えうる self — 幾つかを消した後で止まる
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    ///
    /// # Errors
    /// 上の拒む場合。
    #[flux_rs::spec(fn(&mut Self, Id) -> Result<Cleanup<K>, Refused>)]
    pub fn let_go(&mut self, id: Id) -> Result<Cleanup<K>, Refused> {
        let mut remains = Vec::new();
        self.loosen(id, &mut remains)?;
        Ok(Cleanup(remains))
    }

    /// [`Objects::release`] の、消えたものを `remains` に足す形。
    #[flux_rs::spec(fn(&mut Self, Id, &mut Vec<Remains<K>>) -> Result<u32, Refused>)]
    fn drop_one(&mut self, id: Id, remains: &mut Vec<Remains<K>>) -> Result<u32, Refused> {
        let object = self.get_mut(id).ok_or(Refused::Missing)?;
        let lowered = lower(Counts { refs: object.refs, holds: object.holds });
        if let Lowered::Left(left) = lowered {
            object.refs = left;
            return Ok(left);
        }
        object.refs = 0;
        let parents = object.parents.clone();
        if lowered == Lowered::Gone {
            self.destroy(id, remains)?;
        }
        for parent in parents {
            self.drop_one(parent, remains)?;
        }
        Ok(0)
    }

    /// [`Objects::let_go`] の、消えたものを `remains` に足す形。
    #[flux_rs::spec(fn(&mut Self, Id, &mut Vec<Remains<K>>) -> Result<(), Refused>)]
    fn loosen(&mut self, id: Id, remains: &mut Vec<Remains<K>>) -> Result<(), Refused> {
        let object = self.get_mut(id).ok_or(Refused::Missing)?;
        object.holds = object.holds.checked_sub(1).ok_or(Refused::NotHeld)?;
        if object.holds == 0 && object.refs == 0 { self.destroy(id, remains) } else { Ok(()) }
    }

    /// どちらの参照も無いオブジェクトを表から外し、持っていた内の参照を手放す。
    #[flux_rs::spec(fn(&mut Self, Id, &mut Vec<Remains<K>>) -> Result<(), Refused>)]
    fn destroy(&mut self, id: Id, remains: &mut Vec<Remains<K>>) -> Result<(), Refused> {
        let Object { faces, held, kind, private, .. } = self.all.remove(&id).ok_or(Refused::Missing)?;
        let faces: Vec<u32> = faces.into_values().collect();
        for addr in &faces {
            self.faces.remove(addr);
        }
        remains.push(Remains::Faces(faces));
        for other in held.iter().copied().chain(kind.holding()) {
            self.loosen(other, remains)?;
        }
        let outlived = held.iter().any(|other| self.all.contains_key(other));
        remains.push(Remains::Gone { kind, guests: private.guests(), outlived });
        Ok(())
    }
}

#[cfg(test)]
mod tests;
