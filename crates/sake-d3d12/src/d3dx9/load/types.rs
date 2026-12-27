//! 読み込みの頼みと、呼び出しの続き。

use super::*;

/// 呼び出し元の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Request {
    /// 書く面。
    pub(in crate::d3dx9) surface: u32,
    /// 書く矩形の番地 (NULL は面の全体)。
    pub(in crate::d3dx9) to: Va,
    /// 読む画素か画像の番地。
    pub(in crate::d3dx9) memory: Va,
    /// 読む画素の形式。
    pub(in crate::d3dx9) format: u32,
    /// 読む画素の行の間のバイト数。
    pub(in crate::d3dx9) pitch: u32,
    /// 読む矩形 (左・上・右・下)。
    pub(in crate::d3dx9) from: [u32; 4],
    /// フィルタ。
    pub(in crate::d3dx9) filter: u32,
    /// 色抜きの色。
    pub(in crate::d3dx9) key: u32,
    /// `memory` に在るもの。
    pub(in crate::d3dx9) pixels: Pixels,
}

/// 読む元の番地に在るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Pixels {
    /// 形式と行の間を呼び出し元の決めた画素。
    Memory,
    /// 呼び出し元か資源の持つ画像。
    Picture {
        /// バイト数。
        size: u32,
    },
    /// ロックした面の画素。形式は面の形式。
    Surface,
    /// ファイルを読んで置いた画像。呼び出しの終わりに解く。
    Read {
        /// バイト数。
        size: u32,
    },
}

/// 画像から読む版の、画像の置き場の他の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Wish {
    /// 書く面。
    pub(super) surface: u32,
    /// 書く矩形の番地。
    pub(super) to: Va,
    /// 読む矩形の番地 (NULL は画像の全体)。
    pub(super) from: Va,
    /// フィルタ。
    pub(super) filter: u32,
    /// 色抜きの色。
    pub(super) key: u32,
    /// D3DXIMAGE_INFO を書く番地 (NULL は書かない)。
    pub(super) info: Va,
}

/// 読んでいるファイルと、読み終えた中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// 呼び出し元の頼み。
    pub(super) wish: Wish,
    /// 読み終えた中身。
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
    pub(super) format: u32,
    /// 書く矩形 (左・上・右・下)。
    pub(super) rect: [u32; 4],
}

/// ロックした面の行の間のバイト数と先頭の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Locked {
    pub(in crate::d3dx9) pitch: u32,
    pub(in crate::d3dx9) bits: u32,
}

/// 呼んで戻りを待っている方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// GetDesc。
    Described,
    /// LockRect。
    Locked {
        /// 書く先。
        target: Target,
    },
    /// AddRef。
    Held {
        /// 書く先。
        target: Target,
        /// ロックした所。
        locked: Locked,
    },
    /// UnlockRect。
    Unlocked {
        /// 頼みの答え。
        answer: u32,
    },
    /// Release。
    Released {
        /// 頼みの答え。
        answer: u32,
    },
}

/// 方法を呼んで待つ間の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 呼び出し元の頼み。
    pub(super) request: Request,
    /// 待っている方法。
    pub(super) step: Step,
    /// 読み込みの答えの行き先。
    pub(super) after: After,
}

/// 読み込みの答えの行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// 呼び出しの答え。
    Answer,
    /// D3DXLoadSurfaceFromSurface が読む面を解く。
    Surface(from_surface::Tail),
}

impl After {
    pub(super) fn done(self, ctx: &mut Ctx<'_, '_, D3dx9>, answer: u32) -> Result<Reply, End> {
        match self {
            After::Answer => Ok(Reply::Return(answer)),
            After::Surface(tail) => from_surface::loaded(ctx, tail, answer),
        }
    }
}
