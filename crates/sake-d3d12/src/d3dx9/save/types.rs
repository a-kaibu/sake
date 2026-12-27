//! 保存の呼び出しの続き。

use super::*;

/// ロックした段。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Held {
    /// 面。
    #[save(1)]
    pub(super) surface: u32,
    /// D3DFORMAT。
    #[save(2)]
    pub(super) format: u32,
    /// 読む大きさ。
    #[save(3)]
    pub(super) size: Size<u32>,
    /// 読み始める番地。
    #[save(4)]
    pub(super) bits: u32,
    /// 行の間。
    #[save(5)]
    pub(super) pitch: u32,
}

/// 呼び出しの続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 面かテクスチャ。
    #[save(1)]
    pub(super) object: u32,
    /// ID3DXBuffer を書く先。
    #[save(2)]
    pub(super) out: Va,
    /// D3DXIMAGE_FILEFORMAT。
    #[save(3)]
    pub(super) file: u32,
    /// 読む矩形の番地 (NULL は全体)。
    #[save(4)]
    pub(super) rect: Va,
    /// 次に戻る所。
    #[save(5)]
    pub(super) step: Step,
    /// 書く段の数。
    #[save(6)]
    pub(super) levels: u32,
    /// 今の段。
    #[save(7)]
    pub(super) level: u32,
    /// 取った段。
    #[save(8)]
    pub(super) held: Vec<Held>,
    /// 呼び出しの答え。
    #[save(9)]
    pub(super) answer: u32,
}

/// 呼んだ方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// テクスチャの GetType。
    #[save(1)]
    Kind,
    /// GetLevelDesc。
    #[save(2)]
    Described,
    /// GetLevelCount。
    #[save(3)]
    Counted,
    /// GetSurfaceLevel。
    #[save(4)]
    Surfaced,
    /// 面の一度目の GetDesc。
    #[save(5)]
    Desc,
    /// LockRect。
    #[save(6)]
    Locked,
    /// AddRef。
    #[save(7)]
    Referenced,
    /// 面の二度目の GetDesc。
    #[save(8)]
    Again,
    /// UnlockRect。
    #[save(9)]
    Unlocked,
    /// ロックに対する Release。
    #[save(10)]
    Released,
    /// GetSurfaceLevel に対する Release。
    #[save(11)]
    Dropped,
}

impl Job {
    pub(super) const fn of_texture(&self) -> bool {
        self.levels != 0
    }

    pub(super) const fn name(&self) -> &'static str {
        if self.of_texture() { TEXTURE_NAME } else { SURFACE_NAME }
    }
}

pub(super) const fn start(object: ComObject, out: Va, file: u32, rect: Va, levels: u32, step: Step) -> Job {
    Job { object: object.0, out, file, rect, step, levels, level: 0, held: Vec::new(), answer: 0 }
}
