//! DirectInput のオブジェクト: 参照の数を共にする、インターフェイスごとの別のポインタ (面)。
//!
//! Windows 実機 (guest/dinput8.golden の *.query.*): 同じインターフェイスの照会は同じポインタ、A と W と IUnknown は互いに
//! 別のポインタを返し、参照の数はどのポインタからも同じ一つを数える。

use std::collections::BTreeMap;

use kome::Resource;

use super::device::Device;
use crate::end::End;
use crate::win::ole32::com::{Released, released};
use crate::win::state;

/// オブジェクトのポインタの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Face {
    /// A のインターフェイス。
    Ansi,
    /// W のインターフェイス。
    Wide,
    /// IUnknown。
    Unknown,
}

/// オブジェクトの種類と状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// IDirectInput8。
    Input,
    /// システムのキーボードの IDirectInputDevice8。
    Keyboard(Device),
}

/// 一つのオブジェクト。
#[derive(Debug)]
struct Body {
    /// 参照の数。
    refs: u32,
    /// 作ったポインタ (種類ごとに一つ)。
    faces: BTreeMap<Face, u32>,
    /// 種類と状態。
    kind: Kind,
}

/// オブジェクトの番号 (作った順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct BodyId(u64);

/// DirectInput の全てのオブジェクト。
#[derive(Debug, Default)]
pub(crate) struct Objects {
    bodies: BTreeMap<BodyId, Body>,
    /// ポインタからオブジェクトへ。
    owners: BTreeMap<u32, BodyId>,
    /// 次のオブジェクトの番号。
    next: u64,
}

/// 参照を一つ減らした後。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Dropped {
    /// 残りの参照の数。
    Left(u32),
    /// 最後の参照だった: 空ける区画。
    Last(Vec<u32>),
}

impl Objects {
    /// 新しいオブジェクトを、`face` のポインタ `addr` で覚える。
    ///
    /// # 契約
    /// - 前: `addr` は作ったばかりの区画 @caller
    /// - 後: `addr` は参照 1 の `kind` のオブジェクト @test(faces_share_one_reference_count)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (表に載せるだけ)
    #[flux_rs::spec(fn(&mut Self, Face, u32, Kind))]
    pub(crate) fn insert(&mut self, face: Face, addr: u32, kind: Kind) {
        let id = BodyId(self.next);
        self.next = self.next.wrapping_add(1);
        self.bodies.insert(id, Body { refs: 1, faces: BTreeMap::from([(face, addr)]), kind });
        self.owners.insert(addr, id);
    }

    /// ポインタ `addr` のオブジェクト。
    ///
    /// # 契約
    /// - 拒む: DirectInput のオブジェクトのポインタでなければ `None`
    /// - 後: そのオブジェクトの種類と状態 @test(faces_share_one_reference_count)
    #[must_use]
    pub(crate) fn kind(&self, addr: u32) -> Option<Kind> {
        self.owners.get(&addr).and_then(|id| self.bodies.get(id)).map(|body| body.kind)
    }

    /// ポインタ `addr` の装置の状態。
    ///
    /// # 契約
    /// - 拒む: 装置のポインタでなければ `None`
    /// - 後: 装置の状態を書き換えられる形で貸す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<&mut Device>)]
    pub(crate) fn device_mut(&mut self, addr: u32) -> Option<&mut Device> {
        let id = self.owners.get(&addr)?;
        match &mut self.bodies.get_mut(id)?.kind {
            Kind::Keyboard(device) => Some(device),
            Kind::Input => None,
        }
    }

    /// ポインタ `addr` のオブジェクトの、既に作った `face` のポインタ。
    ///
    /// # 契約
    /// - 拒む: まだ作っていないか、オブジェクトのポインタでなければ `None`
    /// - 後: `face` のポインタ @test(faces_share_one_reference_count)
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u32, Face) -> Option<u32>)]
    pub(crate) fn face(&self, addr: u32, face: Face) -> Option<u32> {
        self.bodies.get(self.owners.get(&addr)?)?.faces.get(&face).copied()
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
    #[flux_rs::spec(fn(&mut Self, u32, Face, u32) -> Result<(), End>)]
    pub(crate) fn add_face(&mut self, addr: u32, face: Face, made: u32) -> Result<(), End> {
        let id = *self.owners.get(&addr).ok_or(state("面を足す DirectInput のオブジェクトが無い"))?;
        self.bodies.get_mut(&id).ok_or(state("DirectInput のオブジェクトの表"))?.faces.insert(face, made);
        self.owners.insert(made, id);
        Ok(())
    }

    /// 参照を一つ増やす。
    ///
    /// # 契約
    /// - 拒む: オブジェクトのポインタでなければ `None`。数があふれれば `Limit(Objects)`
    /// - 後: どのポインタからも同じ一つの数を増やし、増やした後の数 @test(faces_share_one_reference_count)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<Result<u32, End>>)]
    pub(crate) fn retain(&mut self, addr: u32) -> Option<Result<u32, End>> {
        let body = self.bodies.get_mut(self.owners.get(&addr)?)?;
        let Some(refs) = body.refs.checked_add(1) else { return Some(Err(End::Limit(Resource::Objects))) };
        body.refs = refs;
        Some(Ok(refs))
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
    pub(crate) fn release(&mut self, addr: u32) -> Option<Dropped> {
        let id = *self.owners.get(&addr)?;
        let body = self.bodies.get_mut(&id)?;
        match released(body.refs)? {
            Released::Left(left) => {
                body.refs = left.get();
                Some(Dropped::Left(left.get()))
            }
            Released::Last => {
                let faces: Vec<u32> = body.faces.values().copied().collect();
                self.bodies.remove(&id);
                for face in &faces {
                    self.owners.remove(face);
                }
                Some(Dropped::Last(faces))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Dropped, Face, Kind, Objects};

    /// 面は別のポインタで、参照の数は一つ。最後の参照で全ての面を空ける。
    #[test]
    fn faces_share_one_reference_count() {
        let mut objects = Objects::default();
        objects.insert(Face::Ansi, 0x100, Kind::Input);
        objects.insert(Face::Ansi, 0x200, Kind::Input);
        assert_eq!(objects.face(0x100, Face::Wide), None);
        assert!(objects.add_face(0x100, Face::Wide, 0x110).is_ok());
        assert_eq!((objects.face(0x110, Face::Ansi), objects.face(0x110, Face::Wide)), (Some(0x100), Some(0x110)));
        assert!(matches!(objects.retain(0x110), Some(Ok(2))));
        assert_eq!(objects.release(0x100), Some(Dropped::Left(1)));
        assert_eq!(objects.release(0x110), Some(Dropped::Last(vec![0x100, 0x110])));
        assert_eq!((objects.kind(0x100), objects.kind(0x110), objects.kind(0x200)), (None, None, Some(Kind::Input)));
        assert_eq!(objects.release(0x100), None);
        assert!(objects.retain(0x100).is_none());
        assert!(objects.add_face(0x100, Face::Unknown, 0x120).is_err());
    }
}
