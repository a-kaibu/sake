//! 面の説明と、呼び出しの続き。

use super::*;

/// 呼び出し元の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Call {
    /// 書く面。
    #[save(1)]
    pub(super) target: u32,
    /// 書く矩形の番地 (NULL は面の全体)。
    #[save(2)]
    pub(super) to: Va,
    /// 読む面。
    #[save(3)]
    pub(super) source: u32,
    /// 読む矩形の番地 (NULL は面の全体)。
    #[save(4)]
    pub(super) from: Va,
    /// フィルタ。
    #[save(5)]
    pub(super) filter: u32,
    /// 色抜きの色。
    #[save(6)]
    pub(super) key: u32,
}

/// D3DSURFACE_DESC のうち使うもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Desc {
    /// 形式。
    #[save(1)]
    pub(super) format: u32,
    /// 置き場。
    #[save(2)]
    pub(super) pool: u32,
    /// 幅。
    #[save(3)]
    pub(super) width: u32,
    /// 高さ。
    #[save(4)]
    pub(super) height: u32,
}

/// 二つの面の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Pair {
    #[save(1)]
    pub(super) target: Desc,
    #[save(2)]
    pub(super) source: Desc,
}

/// 読み込みの後で読む面を解くのに要るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Tail {
    /// 読む面。
    #[save(1)]
    pub(super) source: u32,
    /// 解く前に装置の協調の段を聞くか (読む面が既定の置き場で、書く面が違う置き場)。
    #[save(2)]
    pub(super) asks_device: bool,
}

/// 画素の写し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    /// IDirect3DDevice9::StretchRect。
    Stretch,
    /// IDirect3DDevice9::UpdateSurface。
    Update,
    /// 二つの面をロックして写す。
    Locks,
}

/// D3DPOOL。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pool {
    Default,
    Managed,
    SystemMemory,
    Scratch,
}

impl Pool {
    pub(super) const fn read(code: u32) -> Option<Pool> {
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
pub(super) fn way(Pair { target, source }: Pair) -> Option<Way> {
    match (Pool::read(source.pool)?, Pool::read(target.pool)?) {
        (Pool::Default, Pool::Default) => Some(Way::Stretch),
        (Pool::SystemMemory, Pool::Default) => (source.format == target.format).then_some(Way::Update),
        (Pool::Default, Pool::Managed | Pool::Scratch) | (Pool::Scratch, Pool::Default) => None,
        (Pool::Default, Pool::SystemMemory) | (Pool::Managed | Pool::SystemMemory | Pool::Scratch, Pool::Managed | Pool::SystemMemory | Pool::Scratch) | (Pool::Managed, Pool::Default) => Some(Way::Locks),
    }
}

/// 呼んで戻りを待っている方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// 書く面の GetDesc。
    #[save(1)]
    TargetDescribed {
        #[save(1)]
        call: Call,
    },
    /// 読む面の GetDesc。
    #[save(2)]
    SourceDescribed {
        #[save(1)]
        call: Call,
        #[save(2)]
        target: Desc,
    },
    /// 読む面の GetDevice。
    #[save(3)]
    Device {
        #[save(1)]
        call: Call,
        #[save(2)]
        pair: Pair,
    },
    /// 装置の StretchRect か UpdateSurface。
    #[save(4)]
    Copied {
        #[save(1)]
        device: u32,
    },
    /// 装置の Release。この後で呼び出しは終わる。
    #[save(5)]
    Done,
    /// 装置の Release。この後で読む面をロックする。
    #[save(6)]
    Dropped {
        #[save(1)]
        call: Call,
        #[save(2)]
        pair: Pair,
    },
    /// ロックする前の、読む面の二度目の GetDesc。
    #[save(7)]
    Redescribed {
        #[save(1)]
        call: Call,
        #[save(2)]
        pair: Pair,
    },
    /// 読む面の LockRect。
    #[save(8)]
    Locked {
        #[save(1)]
        call: Call,
        #[save(2)]
        pair: Pair,
        /// 読む矩形。
        #[save(3)]
        rect: [u32; 4],
    },
    /// 読む面の AddRef。
    #[save(9)]
    Held {
        #[save(1)]
        call: Call,
        #[save(2)]
        pair: Pair,
        #[save(3)]
        rect: [u32; 4],
        /// ロックした所。
        #[save(4)]
        locked: Locked,
    },
    /// 解く前の、読む面の GetDevice。
    #[save(10)]
    Asked {
        #[save(1)]
        tail: Tail,
        /// 読み込みの答え。
        #[save(2)]
        answer: u32,
    },
    /// 装置の TestCooperativeLevel。
    #[save(11)]
    Cooperated {
        #[save(1)]
        tail: Tail,
        #[save(2)]
        answer: u32,
        #[save(3)]
        device: u32,
    },
    /// 解く前の装置の Release。
    #[save(12)]
    Unheld {
        #[save(1)]
        tail: Tail,
        #[save(2)]
        answer: u32,
    },
    /// 読む面の UnlockRect。
    #[save(13)]
    Unlocked {
        #[save(1)]
        source: u32,
        #[save(2)]
        answer: u32,
    },
    /// 読む面の Release。
    #[save(14)]
    Released {
        #[save(1)]
        answer: u32,
    },
}
