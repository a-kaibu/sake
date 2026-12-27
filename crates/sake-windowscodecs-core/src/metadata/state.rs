//! メタデータの読み手と、名前の列挙の状態。

use std::rc::Rc;

use sake_image::{Meta, Place};
use sake_ordered::BTreeSet;
use sake_save::Save;

/// 塊の並びの出どころ。
#[derive(Clone, Debug, Save)]
pub struct Source {
    /// デコーダーか、その絵のポインタ。参照を一つ持つ。
    pub owner: u32,
    /// 絵の番目。ファイルの全体なら `None`。
    pub picture: Option<u32>,
    /// 塊の並び。
    pub meta: Rc<Meta>,
    /// 並びの全体か、その中の塊。
    pub place: Place,
}

/// メタデータの読み手。
#[derive(Clone, Debug, Save)]
pub struct MetaReader {
    /// 出どころ。
    pub source: Source,
    /// 居場所。全体なら空。
    pub path: Vec<u16>,
}

/// 名前の並びの途中。
#[derive(Clone, Debug, Save)]
pub struct Listing {
    /// 出どころ。
    pub source: Source,
    /// 次の名前の番目。
    pub at: usize,
    /// Clone で作った写しか。写しは出どころの参照を一つ増やしたまま、放しても減らさない。
    pub copied: bool,
}

/// 一つの塊の並びから、これまでに読んだところ。
#[derive(Clone, Debug, Save)]
pub struct Asked {
    /// 塊の並び。
    pub meta: Rc<Meta>,
    /// 中を開いた塊。
    pub opened: BTreeSet<Place>,
    /// 初めから読んだ塊の数。
    pub reached: usize,
    /// 塊を探して、流れを読み進めたか。
    pub sought: bool,
}
