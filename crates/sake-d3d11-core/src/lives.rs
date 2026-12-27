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
mod objects;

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
#[must_use]
pub const fn lower(counts: Counts) -> Lowered {
    match (counts.refs.saturating_sub(1), counts.holds) {
        (0, 0) => Lowered::Gone,
        (0, _) => Lowered::Hidden,
        (left, _) => Lowered::Left(left),
    }
}

#[cfg(test)]
mod tests;
