//! 処理がプロセスのヒープへ頼むこと。

use sake_winapi::step::Ask;

/// ヒープへの頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heap {
    /// この大きさのブロック (中身は前に使ったまま)。
    Block(u32),
    /// 0 で埋めたこの大きさのブロック。
    Zeroed(u32),
    /// ゲストの渡したこのブロックを返す。
    Free(u32),
    /// 自分で取ったこのブロックを返す (ブロックでなければ内部の障害)。
    Return(u32),
}

impl Ask for Heap {
    /// 確保は番地 (できなければ `None`)、返すのは返せたときだけ `Some`。
    type Reply = Option<u32>;
}
