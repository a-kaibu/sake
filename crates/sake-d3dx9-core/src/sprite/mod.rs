//! ID3DXSprite。装置への呼び出しの列を作り、描くものを四角形にする。
//!
//! 装置はゲストの書いたオブジェクトかもしれないので、Windows と同じ順に仮想関数を呼ぶ。呼ぶ順と渡す値、頂点は Windows 実機の記録
//! (guest/d3dxsprite.golden) で確かめる。

pub mod calls;
pub mod geometry;
pub mod operation;
pub mod order;
pub mod states;
#[cfg(test)]
mod tests;

use sake_ordered::BTreeMap;
use sake_save::Save;

use calls::Item;
use geometry::Quad;

/// Begin の旗。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Modes(pub u32);

impl Modes {
    /// D3DXSPRITE_DONOTSAVESTATE。
    pub const KEEP_NOTHING: u32 = 0x01;
    /// D3DXSPRITE_DONOTMODIFY_RENDERSTATE。
    pub const KEEP_STATES: u32 = 0x02;
    /// D3DXSPRITE_OBJECTSPACE。
    pub const OBJECT_SPACE: u32 = 0x04;
    /// D3DXSPRITE_BILLBOARD。
    pub const BILLBOARD: u32 = 0x08;
    /// D3DXSPRITE_ALPHABLEND。
    pub const ALPHA_BLEND: u32 = 0x10;
    /// D3DXSPRITE_SORT_TEXTURE。
    pub const BY_TEXTURE: u32 = 0x20;
    /// D3DXSPRITE_SORT_DEPTH_FRONTTOBACK。
    pub const FRONT_TO_BACK: u32 = 0x40;
    /// D3DXSPRITE_SORT_DEPTH_BACKTOFRONT。
    pub const BACK_TO_FRONT: u32 = 0x80;
    /// D3DXSPRITE_DO_NOT_ADDREF_TEXTURE。
    pub const NO_ADD_REF: u32 = 0x100;

    /// 旗 `flag` のどれかが立つか。
    #[must_use]
    pub const fn any(self, flag: u32) -> bool {
        self.0 & flag != 0
    }
}

/// 作るときに装置の能力から取るもの。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Caps {
    /// TextureFilterCaps。
    #[save(1)]
    pub filters: u32,
    /// AlphaCmpCaps。
    #[save(2)]
    pub comparisons: u32,
    /// MaxAnisotropy。
    #[save(3)]
    pub anisotropy: u32,
}

/// ハードウェアの描ける形式を聞くときの値。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Adapter {
    /// アダプターの番号。
    #[save(1)]
    pub number: u32,
    /// D3DDEVTYPE。
    #[save(2)]
    pub kind: u32,
    /// 描く先の形式。
    #[save(3)]
    pub target: u32,
    /// 画面の形式。
    #[save(4)]
    pub display: u32,
}

/// 行列の 16 語。
pub type Words = [u32; 16];

/// 単位行列の 16 語。
pub const IDENTITY: Words = [0x3F80_0000, 0, 0, 0, 0, 0x3F80_0000, 0, 0, 0, 0, 0x3F80_0000, 0, 0, 0, 0, 0x3F80_0000];

/// SetWorldViewLH・RH の覚える値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct WorldView {
    /// 世界と視点の行列の積。
    #[save(1)]
    pub product: Words,
    /// 右手系か。
    #[save(2)]
    pub right_handed: bool,
}

impl Default for WorldView {
    fn default() -> Self {
        Self { product: IDENTITY, right_handed: true }
    }
}

/// 装置の上に作ったもの。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Resources {
    /// 頂点の番号のバッファ (0 は無い)。
    #[save(1)]
    pub indices: u32,
    /// 頂点のバッファ (0 は無い)。
    #[save(2)]
    pub vertices: u32,
    /// 状態ブロックを、作った順に (状態を覚えるもの、置くものの組が三つ)。
    #[save(3)]
    pub blocks: Vec<u32>,
}

/// 一つのスプライト。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Sprite {
    /// 装置。
    #[save(1)]
    pub device: u32,
    /// 参照の数。
    #[save(2)]
    pub references: u32,
    /// IDirect3D9。
    #[save(3)]
    pub factory: u32,
    /// 頂点の宣言。
    #[save(4)]
    pub declaration: u32,
    /// 装置の能力。
    #[save(5)]
    pub caps: Caps,
    /// 形式を聞くときの値。
    #[save(6)]
    pub adapter: Adapter,
    /// 装置の上に作ったもの。
    #[save(7)]
    pub resources: Resources,
    /// Begin の旗 (Begin していなければ `None`)。
    #[save(8)]
    pub begun: Option<Modes>,
    /// 頂点のバッファの次に書く四角形の番号。
    #[save(9)]
    pub cursor: u32,
    /// 最後に大きさを聞いたテクスチャと、その幅と高さ。
    #[save(10)]
    pub described: Option<(u32, [u32; 2])>,
    /// まだ描いていないもの。
    #[save(11)]
    pub queue: Vec<Quad>,
    /// SetTransform の行列 (呼んでいなければ `None` で単位行列)。
    #[save(12)]
    pub transform: Option<Words>,
    /// SetWorldViewLH・RH の値 (呼んでいなければ `None`)。
    #[save(13)]
    pub world_view: Option<WorldView>,
    /// これから呼ぶもの (後ろが次)。
    #[save(14)]
    pub script: Vec<Item>,
    /// 形式を聞く間だけ持つ描く先の面。
    #[save(15)]
    pub surface: u32,
}

/// 全てのスプライト。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Sprites {
    /// オブジェクトの番地ごとのスプライト。
    #[save(1)]
    pub each: BTreeMap<u32, Sprite>,
    /// 最後に作ったオブジェクトの番地。
    #[save(2)]
    pub newest: u32,
}

impl Sprites {
    /// 番地 `object` に作ったスプライトを覚える。
    pub fn adopt(&mut self, object: u32, sprite: Sprite) {
        self.newest = object;
        self.each.insert(object, sprite);
    }
}
