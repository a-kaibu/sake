//! PROCESSVERTICES が作る頂点の置き場。

use sake_raster::soft3d::clip::ClipVertex;

use super::{Refusal, VERTEX};

/// 作った頂点一つ。
#[derive(Clone, Copy)]
pub enum Slot {
    /// 写した D3DTLVERTEX。
    Screen([u8; VERTEX]),
    /// 変換した頂点 (切り取る前の座標)。
    Clip(ClipVertex),
}

/// 描く命令が指す頂点の並び。
pub enum Gathered {
    /// 画面の座標の頂点を描く順に並べたバイト列。
    Screen(Vec<u8>),
    /// 変換した頂点を描く順に並べた列。
    Clip(Vec<ClipVertex>),
}

/// 作る頂点の置き場。
pub struct Slots(Vec<Option<Slot>>);

impl Slots {
    /// 空の置き場を `count` 個持つ。
    #[must_use]
    pub fn new(count: u16) -> Self {
        Self(vec![None; usize::from(count)])
    }

    /// `dest` 番目から `made` を置く。
    ///
    /// # Errors
    ///
    /// 置き場の外に出れば [`Refusal::Vertex`]。
    pub fn put(&mut self, dest: u16, made: &[Slot]) -> Result<(), Refusal> {
        let from = usize::from(dest);
        let into = self.0.get_mut(from..from.saturating_add(made.len())).ok_or(Refusal::Vertex)?;
        for (slot, vertex) in into.iter_mut().zip(made) {
            *slot = Some(*vertex);
        }
        Ok(())
    }

    /// `indices` の指す頂点を並べる。写した頂点と変換した頂点を一つの命令で混ぜる答えは測っていない。
    ///
    /// # Errors
    ///
    /// 作っていない頂点か、混ざった並びなら [`Refusal`]。
    pub fn gathered(&self, indices: &[u16]) -> Result<Gathered, Refusal> {
        let mut screen = Vec::new();
        let mut clip = Vec::new();
        for index in indices {
            match self.0.get(usize::from(*index)).copied().flatten().ok_or(Refusal::Vertex)? {
                Slot::Screen(bytes) => screen.extend_from_slice(&bytes),
                Slot::Clip(vertex) => clip.push(vertex),
            }
        }
        match (screen.is_empty(), clip.is_empty()) {
            (false, false) => Err(Refusal::Form),
            (true, false) => Ok(Gathered::Clip(clip)),
            (false | true, true) => Ok(Gathered::Screen(screen)),
        }
    }
}
