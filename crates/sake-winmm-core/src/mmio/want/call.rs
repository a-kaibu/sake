//! mmio の一つの呼び出しが行うこと。

use sake_save::Save;
use crate::riff::{Chunk, Find};
use super::File;

/// mmio の関数一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Call {
    /// mmioOpen (手続きを決めた後)。
    Open {
        /// 名前があるか。
        named: bool,
    },
    /// mmioClose。
    Close {
        /// 旗。
        flags: u32,
    },
    /// mmioRead。
    Read {
        /// 読む先。
        to: u32,
        /// 数。
        count: u32,
    },
    /// mmioWrite。
    Write {
        /// 書く元。
        from: u32,
        /// 数。
        count: u32,
    },
    /// mmioSeek。
    Seek {
        /// 動く量。
        offset: u32,
        /// 元。
        origin: u32,
    },
    /// mmioFlush。
    Flush {
        /// 旗。
        flags: u32,
    },
    /// mmioSetBuffer。
    SetBuffer {
        /// 新しい入れ物。
        buffer: u32,
        /// 大きさ。
        size: u32,
    },
    /// mmioAdvance。
    Advance {
        /// 呼び手の MMIOINFO の番地と中身。
        given: Option<(u32, File)>,
        /// 旗。
        flags: u32,
    },
    /// mmioDescend。
    Descend {
        /// MMCKINFO の番地。
        at: u32,
        /// 親。
        parent: Option<Chunk>,
        /// 探し方。
        find: Find,
    },
    /// mmioAscend。
    Ascend {
        /// MMCKINFO の番地。
        at: u32,
        /// その中身。
        chunk: Chunk,
    },
    /// mmioCreateChunk。
    CreateChunk {
        /// MMCKINFO の番地。
        at: u32,
        /// 旗。
        flags: u32,
    },
    /// mmioSendMessage。
    Send {
        /// 知らせ。
        message: u32,
        /// 一つ目の引数 (LPARAM)。
        first: u64,
        /// 二つ目の引数 (LPARAM)。
        second: u64,
    },
}

impl Call {
    /// 関数の名前 (mmioOpen は ANSI の名前を渡すもの)。
    #[must_use]
    pub const fn api(self) -> &'static str {
        match self {
            Call::Open { .. } => "mmioOpenA",
            Call::Close { .. } => "mmioClose",
            Call::Read { .. } => "mmioRead",
            Call::Write { .. } => "mmioWrite",
            Call::Seek { .. } => "mmioSeek",
            Call::Flush { .. } => "mmioFlush",
            Call::SetBuffer { .. } => "mmioSetBuffer",
            Call::Advance { .. } => "mmioAdvance",
            Call::Descend { .. } => "mmioDescend",
            Call::Ascend { .. } => "mmioAscend",
            Call::CreateChunk { .. } => "mmioCreateChunk",
            Call::Send { .. } => "mmioSendMessage",
        }
    }
}
