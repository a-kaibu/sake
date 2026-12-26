//! 参照の数を共にする、インターフェイスごとの別のポインタ (面) を持つ COM のオブジェクト。
//!
//! Windows 実機 (guest/dinput8.golden の *.query.*、guest/comgraph.golden の cross.*): 同じ面の照会は同じポインタ、違う面は
//! 互いに別のポインタを返し、参照の数はどのポインタからも同じ一つを数える。

use crate::win::args::ComObject;
use sake_save::Save;
use sake_ordered::BTreeMap;

use kome::Resource;

use super::com::{Released, added, released};
use crate::end::End;
use crate::win::state;

/// 一つのオブジェクト。
#[derive(Debug, Save)]
struct Body<F: Ord, K> {
    /// 参照の数。
    #[save(1)]
    refs: u32,
    /// 作ったポインタ (種類ごとに一つ)。
    #[save(2)]
    faces: BTreeMap<F, u32>,
    /// 種類と状態。
    #[save(3)]
    kind: K,
}

/// オブジェクトの番号 (作った順)。使い回さない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct BodyId(u64);

/// 一つの DLL の全てのオブジェクト。`F` はポインタの種類、`K` はオブジェクトの種類と状態。
#[derive(Debug, Save)]
pub struct SharedObjects<F: Ord, K> {
    #[save(1)]
    bodies: BTreeMap<BodyId, Body<F, K>>,
    /// ポインタからオブジェクトへ。
    #[save(2)]
    owners: BTreeMap<u32, BodyId>,
    /// 次のオブジェクトの番号。
    #[save(3)]
    next: u64,
}

/// 参照を一つ減らした後。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dropped {
    /// 残りの参照の数。
    Left(u32),
    /// 最後の参照だった: 空ける区画。
    Last(Vec<u32>),
}

impl<F: Ord, K> Default for SharedObjects<F, K> {
    fn default() -> SharedObjects<F, K> {
        SharedObjects { bodies: BTreeMap::new(), owners: BTreeMap::new(), next: 0 }
    }
}

impl<F: Copy + Ord, K> SharedObjects<F, K> {
    /// ポインタ `addr` のオブジェクトの種類と状態を借りる。
    ///
    /// # 契約
    /// - 拒む: オブジェクトのポインタでなければ `None`
    /// - 後: そのオブジェクトの種類と状態を貸す @test(faces_share_one_reference_count)
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[must_use]
    pub fn kind_ref(&self, addr: u32) -> Option<&K> {
        Some(&self.bodies.get(self.owners.get(&addr)?)?.kind)
    }

    /// 新しいオブジェクトを、`face` のポインタ `addr` で覚える。
    ///
    /// # 契約
    /// - 前: `addr` は作ったばかりの区画 @caller
    /// - 後: `addr` は参照 1 の `kind` のオブジェクト @test(faces_share_one_reference_count)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (表に載せるだけ)
    #[flux_rs::spec(fn(&mut Self, F, u32, K))]
    pub fn insert(&mut self, face: F, addr: u32, kind: K) {
        let id = BodyId(self.next);
        self.next = self.next.wrapping_add(1);
        self.bodies.insert(id, Body { refs: 1, faces: BTreeMap::from([(face, addr)]), kind });
        self.owners.insert(addr, id);
    }

    /// ポインタ `addr` のオブジェクト。
    ///
    /// # 契約
    /// - 拒む: オブジェクトのポインタでなければ `None`
    /// - 後: そのオブジェクトの種類と状態 @test(faces_share_one_reference_count)
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[must_use]
    pub fn kind(&self, addr: u32) -> Option<K>
    where
        K: Copy,
    {
        self.kind_ref(addr).copied()
    }

    /// 全てのオブジェクトの種類と状態 (作った順)。
    ///
    /// # 契約
    /// - 後: 生きているオブジェクトごとに一つ @test(faces_share_one_reference_count)
    ///
    /// 篩型で絞らない: オブジェクトはいくつでも (写すだけ)
    #[must_use]
    pub fn kinds(&self) -> Vec<K>
    where
        K: Copy,
    {
        self.bodies.values().map(|body| body.kind).collect()
    }

    /// 生きているオブジェクトに、`wanted` を満たすものがあるか。
    ///
    /// # 契約
    /// - 後: 一つでも満たせば `true` @test(faces_share_one_reference_count)
    ///
    /// 篩型で絞らない: オブジェクトはいくつでも (尋ねるだけ)
    pub fn any(&self, wanted: impl Fn(&K) -> bool) -> bool {
        self.bodies.values().any(|body| wanted(&body.kind))
    }

    /// ポインタ `addr` のオブジェクトの、既に作った `face` のポインタ。
    ///
    /// # 契約
    /// - 拒む: まだ作っていないか、オブジェクトのポインタでなければ `None`
    /// - 後: `face` のポインタ @test(faces_share_one_reference_count)
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    pub fn face(&self, addr: u32, face: F) -> Option<u32> {
        self.bodies.get(self.owners.get(&addr)?)?.faces.get(&face).copied()
    }

    /// ポインタ `addr` のオブジェクトの番号。面が違っても同じ。
    ///
    /// # 契約
    /// - 拒む: オブジェクトのポインタでなければ `None`
    /// - 後: そのオブジェクトの番号 @test(faces_share_one_reference_count)
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[must_use]
    pub fn identity(&self, addr: u32) -> Option<BodyId> {
        self.owners.get(&addr).copied()
    }

    /// ポインタ `addr` の種類。
    ///
    /// # 契約
    /// - 拒む: オブジェクトのポインタでなければ `None`
    /// - 後: `addr` を作ったときの種類 @test(faces_share_one_reference_count)
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[must_use]
    pub fn face_at(&self, addr: u32) -> Option<F> {
        let body = self.bodies.get(self.owners.get(&addr)?)?;
        body.faces.iter().find(|(_, made)| **made == addr).map(|(face, _)| *face)
    }

    /// ポインタ `addr` のオブジェクトに、`face` の新しいポインタ `made` を足す。
    ///
    /// # 契約
    /// - 前: `made` は作ったばかりの区画で、`face` のポインタはまだ無い @caller
    /// - 拒む: `addr` がオブジェクトのポインタでなければ内部の不変条件の違反
    /// - 後: `made` は `addr` と同じオブジェクトのポインタ。参照の数は変えない @test(faces_share_one_reference_count)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表に載せるだけ)
    #[flux_rs::spec(fn(&mut Self, ComObject, F, u32) -> Result<(), End>)]
    pub fn add_face(&mut self, ComObject(addr): ComObject, face: F, made: u32) -> Result<(), End> {
        let id = *self.owners.get(&addr).ok_or(state("面を足す COM のオブジェクトが無い"))?;
        let body = self.bodies.get_mut(&id).ok_or(state("COM のオブジェクトの表"))?;
        body.faces.insert(face, made);
        self.owners.insert(made, id);
        Ok(())
    }

    /// 参照を一つ増やす。
    ///
    /// # 契約
    /// - 拒む: オブジェクトのポインタでなければ `missing`。数があふれれば `Limit(Objects)`
    /// - 後: どのポインタからも同じ一つの数を増やし、増やした後の数 @test(faces_share_one_reference_count)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, End) -> Result<u32, End>)]
    pub fn add_ref(&mut self, addr: u32, missing: End) -> Result<u32, End> {
        let Some(id) = self.owners.get(&addr) else { return Err(missing) };
        let Some(body) = self.bodies.get_mut(id) else { return Err(missing) };
        body.refs = added(body.refs).ok_or(End::Limit(Resource::Objects))?;
        Ok(body.refs)
    }

    /// 参照を一つ減らし、最後ならオブジェクトと全てのポインタを忘れる。
    ///
    /// # 契約
    /// - 拒む: オブジェクトのポインタでないか参照が 0 なら `None`
    /// - 後: 残りの数か、最後だったなら空ける全てのポインタの区画 @test(faces_share_one_reference_count)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<Dropped>)]
    pub fn release(&mut self, addr: u32) -> Option<Dropped> {
        self.release_kind(addr).map(|(dropped, _)| dropped)
    }

    /// [`SharedObjects::release`] と同じに減らし、最後だったなら忘れたオブジェクトの種類と状態も渡す。
    ///
    /// # 契約
    /// - 拒む: オブジェクトのポインタでないか参照が 0 なら `None`
    /// - 後: [`SharedObjects::release`] の答えと、最後だったなら種類と状態 @test(faces_share_one_reference_count)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<(Dropped, Option<K>)>)]
    pub fn release_kind(&mut self, addr: u32) -> Option<(Dropped, Option<K>)> {
        let id = *self.owners.get(&addr)?;
        let body = self.bodies.get_mut(&id)?;
        match released(body.refs)? {
            Released::Left(left) => {
                body.refs = left.get();
                Some((Dropped::Left(left.get()), None))
            }
            Released::Last => {
                let faces: Vec<u32> = body.faces.values().copied().collect();
                let kind = self.bodies.remove(&id).map(|body| body.kind);
                for face in &faces {
                    self.owners.remove(face);
                }
                Some((Dropped::Last(faces), kind))
            }
        }
    }

    /// ポインタ `addr` のオブジェクトの種類と状態を、書き換えられる形で借りる。
    ///
    /// # 契約
    /// - 拒む: オブジェクトのポインタでなければ `None`
    /// - 後: そのオブジェクトの種類と状態を貸す @test(faces_share_one_reference_count)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<&mut K>)]
    pub fn kind_mut(&mut self, addr: u32) -> Option<&mut K> {
        Some(&mut self.bodies.get_mut(self.owners.get(&addr)?)?.kind)
    }
}

#[cfg(test)]
mod tests {
    use super::{Dropped, SharedObjects};
    use crate::win::state;

    /// 面は別のポインタで、参照の数は一つ。最後の参照で全ての面を空ける。
    #[test]
    fn faces_share_one_reference_count() {
        let mut objects: SharedObjects<u8, char> = SharedObjects::default();
        objects.insert(0, 0x100, 'a');
        objects.insert(0, 0x200, 'b');
        assert_eq!(objects.kinds(), ['a', 'b']);
        assert!(objects.any(|&kind| kind == 'b') && !objects.any(|&kind| kind == 'c'));
        assert_eq!(objects.face(0x100, 1), None);
        assert!(objects.add_face(crate::win::args::ComObject(0x100), 1, 0x110).is_ok());
        assert_eq!((objects.face(0x110, 0), objects.face(0x110, 1)), (Some(0x100), Some(0x110)));
        assert_eq!((objects.face_at(0x100), objects.face_at(0x110), objects.face_at(0x300)), (Some(0), Some(1), None));
        assert!(matches!(objects.add_ref(0x110, state("無い")), Ok(2)));
        if let Some(kind) = objects.kind_mut(0x110) {
            *kind = 'c';
        }
        assert_eq!((objects.kind(0x100), objects.kind_ref(0x110), objects.kind_ref(0x300)), (Some('c'), Some(&'c'), None));
        assert_eq!(objects.kind_mut(0x300), None);
        assert_eq!(objects.release(0x100), Some(Dropped::Left(1)));
        assert_eq!(objects.release(0x110), Some(Dropped::Last(vec![0x100, 0x110])));
        assert_eq!((objects.kind(0x100), objects.kind(0x110), objects.kind(0x200)), (None, None, Some('b')));
        assert_eq!(objects.release(0x100), None);
        assert!(objects.add_ref(0x200, state("無い")).is_ok());
        assert_eq!(objects.release_kind(0x200), Some((Dropped::Left(1), None)));
        assert_eq!(objects.release_kind(0x200), Some((Dropped::Last(vec![0x200]), Some('b'))));
        assert!(objects.add_ref(0x100, state("無い")).is_err());
        assert!(objects.add_face(crate::win::args::ComObject(0x100), 2, 0x120).is_err());
    }
}
