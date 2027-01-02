//! IWICStream。
//!
//! 全て Windows 実機 (guest/wicstream.golden) で測った。
//! - Revert・LockRegion・UnlockRegion・Clone・CopyTo・SetSize は、初期化の前でも引数が NULL でも E_NOTIMPL。
//! - Commit は旗によらず、初期化の後なら S_OK。

use sake_ole32_core::flow::Spot;
use sake_save::Save;

pub mod calls;
pub mod io;
pub mod laying;
mod times;

/// 流れの中身と位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Flow {
    /// 初期化の前。
    New,
    /// 番地 `start` からの `size` バイト。
    Memory {
        /// 始まりの番地。
        start: u32,
        /// バイト数。
        size: u32,
        /// 位置 (大きさ以下)。
        at: Spot<u32>,
    },
    /// 番地のほかの IStream (参照を一つ持つ)。
    Over(u32),
    /// 番地 `under` のほかの IStream (参照を一つ持つ) の、`start` からの `size` バイト。
    Region {
        /// 元の流れ。
        under: u32,
        /// 元の流れの中の始まり。
        start: u64,
        /// バイト数。
        size: u64,
        /// 位置。
        at: Spot<u64>,
    },
    /// ファイル (中身は DLL が持つ)。値は位置。
    File(Spot<u64>),
    /// 書くだけに開いたファイル (中身はディスクにあり、読めない)。値は位置。
    Out(u64),
}
