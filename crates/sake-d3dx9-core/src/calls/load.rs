//! D3DXLoadSurfaceFromMemory・D3DXLoadSurfaceFromSurface と、画像から読む D3DXLoadSurfaceFromFile{InMemory,A,W}・
//! D3DXLoadSurfaceFromResource{A,W}。
//!
//! 面はゲストの書いたオブジェクトかもしれないので、Windows と同じ順に GetDesc、LockRect、AddRef、UnlockRect、Release を呼ぶ
//! (guest/d3dxload.golden、guest/d3dxsurf.golden)。画素の直し方は [`crate::load`] にある。
//!
//! 画像から読む版は、画像を読めるか確かめて情報を書き、読む矩形を画像の中で確かめてから面を呼ぶ (guest/d3dxloadfile.golden)。

use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Halt, Step};

use super::{Math, Need};

mod copy;
mod entry;
mod picture;
mod pixels;
mod surface;
#[cfg(test)]
mod tests;

pub use entry::*;
pub use picture::Wish;
pub use pixels::{blocks_made, write_rows};
pub use surface::Locked;

/// 呼び出し元の頼みのうち、読む元の種類によらないもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Request {
    /// 書く面。
    surface: u32,
    /// 書く矩形の番地 (NULL は面の全体)。
    to: Va,
    /// 読む矩形 (左・上・右・下)。
    from: [u32; 4],
    /// フィルタ。
    filter: u32,
    /// 色抜きの色。
    key: u32,
}

/// ゲストのメモリに行で並ぶ画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Rows {
    /// 読む矩形を数える起点。
    at: Va,
    /// 形式。
    format: u32,
    /// 行の間のバイト数。
    pitch: u32,
}

/// 読む元。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Source {
    /// 形式と行の間を呼び出し元の決めた画素。
    Memory(Rows),
    /// 呼び出し元か資源の持つ画像。
    Picture {
        /// 画像の番地。
        at: Va,
        /// バイト数。
        size: u32,
    },
    /// ファイルから読んだ画像。
    File(Vec<u8>),
    /// ロックした面の画素。形式は面の形式。
    Surface(Rows),
}

/// 面に読み込む仕事。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Job {
    request: Request,
    source: Source,
    after: After,
}

/// 読み込みの答えの行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// 呼び出しの答え。
    Answer,
    /// D3DXLoadSurfaceFromSurface が読む面を解く。
    Surface(copy::Tail),
}

/// 面への読み込みの続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Loading {
    /// 画像のファイルを読んでいる。
    File(Wish),
    /// 画像の資源を引いている。
    Resource(Wish),
    /// 書く面の方法を呼んでいる。
    Surface(Job, surface::Stage),
    /// 面から面への読み込みの方法を呼んでいる。
    Copy(copy::Step),
}

/// この組の関数の一手。
type Next = Result<Step<Need, Loading>, Halt>;

/// 頼みの答え `reply` から `next` の続きを進める。
fn resumed(state: Math<'_>, next: Loading, reply: Returned) -> Next {
    match next {
        Loading::File(wish) => picture::file_read(state, wish, reply),
        Loading::Resource(wish) => picture::resource_found(state, wish, &reply),
        Loading::Surface(job, stage) => surface::returned(state, job, stage, &reply),
        Loading::Copy(step) => copy::returned(state, step, &reply),
    }
}
