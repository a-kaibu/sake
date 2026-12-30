//! 面の説明と写し方。

use sake_save::Save;
use sake_winapi::guest::Va;

/// 呼び出し元の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Call {
    /// 書く面。
    pub(in crate::calls::load) target: u32,
    /// 書く矩形の番地 (NULL は面の全体)。
    pub(in crate::calls::load) to: Va,
    /// 読む面。
    pub(in crate::calls::load) source: u32,
    /// 読む矩形の番地 (NULL は面の全体)。
    pub(in crate::calls::load) from: Va,
    /// フィルタ。
    pub(in crate::calls::load) filter: u32,
    /// 色抜きの色。
    pub(in crate::calls::load) key: u32,
}

/// D3DSURFACE_DESC のうち使うもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Desc {
    /// 形式。
    pub(in crate::calls::load) format: u32,
    /// 置き場。
    pub(in crate::calls::load) pool: u32,
    /// 幅。
    pub(in crate::calls::load) width: u32,
    /// 高さ。
    pub(in crate::calls::load) height: u32,
}

/// 二つの面の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Pair {
    pub(in crate::calls::load) target: Desc,
    pub(in crate::calls::load) source: Desc,
}

/// 読み込みの後で読む面を解くのに要るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Tail {
    /// 読む面。
    pub(in crate::calls::load) source: u32,
    /// 解く前に装置の協調の段を聞くか (読む面が既定の置き場で、書く面が違う置き場)。
    pub(in crate::calls::load) asks_device: bool,
}

/// 画素の写し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::calls::load) enum Way {
    /// IDirect3DDevice9::StretchRect。
    Stretch,
    /// IDirect3DDevice9::UpdateSurface。
    Update,
    /// 二つの面をロックして写す。
    Locks,
}

/// D3DPOOL。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::calls::load) enum Pool {
    Default,
    Managed,
    SystemMemory,
    Scratch,
}

impl Pool {
    pub(in crate::calls::load) const fn read(code: u32) -> Option<Pool> {
        match code {
            0 => Some(Pool::Default),
            1 => Some(Pool::Managed),
            2 => Some(Pool::SystemMemory),
            3 => Some(Pool::Scratch),
            _ => None,
        }
    }
}

/// 大きさが同じで色抜きの無い読み込みの写し方。測っていない組み合わせは `None`。
pub(in crate::calls::load) fn way(Pair { target, source }: Pair) -> Option<Way> {
    match (Pool::read(source.pool)?, Pool::read(target.pool)?) {
        (Pool::Default, Pool::Default) => Some(Way::Stretch),
        (Pool::SystemMemory, Pool::Default) => (source.format == target.format).then_some(Way::Update),
        (Pool::Default, Pool::Managed | Pool::Scratch) | (Pool::Scratch, Pool::Default) => None,
        (Pool::Default, Pool::SystemMemory) | (Pool::Managed | Pool::SystemMemory | Pool::Scratch, Pool::Managed | Pool::SystemMemory | Pool::Scratch) | (Pool::Managed, Pool::Default) => Some(Way::Locks),
    }
}

/// 面の中の、裏返っていない矩形か。
pub(in crate::calls::load) const fn inside([left, top, right, bottom]: [u32; 4], of: Desc) -> bool {
    left <= right && top <= bottom && right <= of.width && bottom <= of.height
}
