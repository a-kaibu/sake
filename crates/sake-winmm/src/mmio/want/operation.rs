//! mmio の一つの呼び出しが行うこと。

use sake_save::Save;
use sake_winmm_core::riff::{Chunk, Find};
use sake_winmm_core::mmio::File;

/// mmio の関数一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Operation {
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
        /// 一つ目の引数。
        first: u32,
        /// 二つ目の引数。
        second: u32,
    },
}

impl Operation {
    /// 関数の名前 (mmioOpen は ANSI の名前を渡すもの)。
    pub(crate) const fn api(self) -> &'static str {
        match self {
            Operation::Open { .. } => "mmioOpenA",
            Operation::Close { .. } => "mmioClose",
            Operation::Read { .. } => "mmioRead",
            Operation::Write { .. } => "mmioWrite",
            Operation::Seek { .. } => "mmioSeek",
            Operation::Flush { .. } => "mmioFlush",
            Operation::SetBuffer { .. } => "mmioSetBuffer",
            Operation::Advance { .. } => "mmioAdvance",
            Operation::Descend { .. } => "mmioDescend",
            Operation::Ascend { .. } => "mmioAscend",
            Operation::CreateChunk { .. } => "mmioCreateChunk",
            Operation::Send { .. } => "mmioSendMessage",
        }
    }
}
