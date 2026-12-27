//! 読み込みの頼みと、呼び出しの続き。

use super::*;

/// 呼び出し元の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Request {
    /// 書く面。
    #[save(1)]
    pub(in crate::d3dx9) surface: u32,
    /// 書く矩形の番地 (NULL は面の全体)。
    #[save(2)]
    pub(in crate::d3dx9) to: Va,
    /// 読む画素か画像の番地。
    #[save(3)]
    pub(in crate::d3dx9) memory: Va,
    /// 読む画素の形式。
    #[save(4)]
    pub(in crate::d3dx9) format: u32,
    /// 読む画素の行の間のバイト数。
    #[save(5)]
    pub(in crate::d3dx9) pitch: u32,
    /// 読む矩形 (左・上・右・下)。
    #[save(6)]
    pub(in crate::d3dx9) from: [u32; 4],
    /// フィルタ。
    #[save(7)]
    pub(in crate::d3dx9) filter: u32,
    /// 色抜きの色。
    #[save(8)]
    pub(in crate::d3dx9) key: u32,
    /// `memory` に在るもの。
    #[save(9, absent = Pixels::Memory)]
    pub(in crate::d3dx9) pixels: Pixels,
}

/// 読む元の番地に在るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Pixels {
    /// 形式と行の間を呼び出し元の決めた画素。
    #[save(1)]
    Memory,
    /// 呼び出し元か資源の持つ画像。
    #[save(2)]
    Picture {
        /// バイト数。
        #[save(1)]
        size: u32,
    },
    /// ロックした面の画素。形式は面の形式。
    #[save(4)]
    Surface,
    /// ファイルを読んで置いた画像。呼び出しの終わりに解く。
    #[save(3)]
    Read {
        /// バイト数。
        #[save(1)]
        size: u32,
    },
}

/// 画像から読む版の、画像の置き場の他の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Wish {
    /// 書く面。
    #[save(1)]
    pub(super) surface: u32,
    /// 書く矩形の番地。
    #[save(2)]
    pub(super) to: Va,
    /// 読む矩形の番地 (NULL は画像の全体)。
    #[save(3)]
    pub(super) from: Va,
    /// フィルタ。
    #[save(4)]
    pub(super) filter: u32,
    /// 色抜きの色。
    #[save(5)]
    pub(super) key: u32,
    /// D3DXIMAGE_INFO を書く番地 (NULL は書かない)。
    #[save(6)]
    pub(super) info: Va,
}

/// 読んでいるファイルと、読み終えた中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// 呼び出し元の頼み。
    #[save(1)]
    pub(super) wish: Wish,
    /// 読み終えた中身。
    #[save(2)]
    pub(super) bytes: Vec<u8>,
}

impl Job {
    /// 呼び出しの終わりに解くブロック。
    ///
    /// # 契約
    /// - 後: ファイルを読んで置いた画像の番地 @test(sake::guests d3dxloadfile::the_default_host_matches_windows)
    pub(in crate::d3dx9) const fn held(&self) -> Option<Va> {
        match self.request.pixels {
            Pixels::Read { .. } => Some(self.request.memory),
            Pixels::Memory | Pixels::Picture { .. } | Pixels::Surface => None,
        }
    }
}

/// 面の形と、書く矩形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Target {
    /// 面の形式。
    #[save(1)]
    pub(super) format: u32,
    /// 書く矩形 (左・上・右・下)。
    #[save(2)]
    pub(super) rect: [u32; 4],
}

/// ロックした面の行の間のバイト数と先頭の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Locked {
    #[save(1)]
    pub(in crate::d3dx9) pitch: u32,
    #[save(2)]
    pub(in crate::d3dx9) bits: u32,
}

/// 呼んで戻りを待っている方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// GetDesc。
    #[save(1)]
    Described,
    /// LockRect。
    #[save(2)]
    Locked {
        /// 書く先。
        #[save(1)]
        target: Target,
    },
    /// AddRef。
    #[save(3)]
    Held {
        /// 書く先。
        #[save(1)]
        target: Target,
        /// ロックした所。
        #[save(2)]
        locked: Locked,
    },
    /// UnlockRect。
    #[save(4)]
    Unlocked {
        /// 頼みの答え。
        #[save(1)]
        answer: u32,
    },
    /// Release。
    #[save(5)]
    Released {
        /// 頼みの答え。
        #[save(1)]
        answer: u32,
    },
}

/// 方法を呼んで待つ間の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 呼び出し元の頼み。
    #[save(1)]
    pub(super) request: Request,
    /// 待っている方法。
    #[save(2)]
    pub(super) step: Step,
    /// 読み込みの答えの行き先。
    #[save(3, absent = After::Answer)]
    pub(super) after: After,
}

/// 読み込みの答えの行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// 呼び出しの答え。
    #[save(1)]
    Answer,
    /// D3DXLoadSurfaceFromSurface が読む面を解く。
    #[save(2)]
    Surface(#[save(1)] from_surface::Tail),
}

impl After {
    pub(super) fn done(self, ctx: &mut Ctx<'_, '_, D3dx9>, answer: u32) -> Result<Reply, End> {
        match self {
            After::Answer => Ok(Reply::Return(answer)),
            After::Surface(tail) => from_surface::loaded(ctx, tail, answer),
        }
    }
}
