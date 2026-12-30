//! 保存の呼び出しの続き。

use sake_core::end::Broken;
use sake_geom::Size;
use sake_num::host_len;
use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

/// ロックした段。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Held {
    /// 面。
    pub(super) surface: u32,
    /// D3DFORMAT。
    pub(super) format: u32,
    /// 読む大きさ。
    pub(super) size: Size<u32>,
    /// 読み始める番地。
    pub(super) bits: u32,
    /// 行の間。
    pub(super) pitch: u32,
}

/// 保存の呼び出しの続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Saving {
    /// 面かテクスチャ。
    pub(super) object: u32,
    /// ID3DXBuffer を書く先。
    pub(super) out: Va,
    /// D3DXIMAGE_FILEFORMAT。
    pub(super) file: u32,
    /// 読む矩形の番地 (NULL は全体)。
    pub(super) rect: Va,
    /// 次に戻る所。
    pub(super) at: At,
    /// 書く段の数。面の保存は 0。
    pub(super) levels: u32,
    /// 今の段。
    pub(super) level: u32,
    /// 取った段。
    pub(super) held: Vec<Held>,
    /// 呼び出しの答え。
    pub(super) answer: u32,
}

/// 頼んだこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum At {
    /// テクスチャの GetType。
    Kind,
    /// GetLevelDesc。
    Described,
    /// GetLevelCount。
    Counted,
    /// GetSurfaceLevel。
    Surfaced,
    /// 面の一度目の GetDesc。
    Desc,
    /// LockRect。
    Locked,
    /// AddRef。
    Referenced,
    /// 最後のエラーを置く。
    Noted,
    /// 面の二度目の GetDesc。
    Again,
    /// ID3DXBuffer を書く。
    Written,
    /// UnlockRect。
    Unlocked,
    /// ロックに対する Release。
    Released,
    /// GetSurfaceLevel に対する Release。
    Dropped,
}

impl Saving {
    pub(super) const fn new(object: u32, out: Va, file: u32, rect: Va, levels: u32, at: At) -> Self {
        Self { object, out, file, rect, at, levels, level: 0, held: Vec::new(), answer: 0 }
    }

    pub(super) const fn of_texture(&self) -> bool {
        self.levels != 0
    }

    pub(super) fn current(&mut self) -> Result<&mut Held, Halt> {
        let level = host_len(self.level);
        self.held.get_mut(level).ok_or(Halt::Broken(Broken::State("取っていない段")))
    }
}
