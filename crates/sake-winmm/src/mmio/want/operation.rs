//! mmio の一つの呼び出しが行うこと。

use sake_save::Save;
use sake_winmm_core::riff::{Chunk, Find};
use sake_winmm_core::mmio::File;

/// mmio の関数一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Operation {
    /// mmioOpen (手続きを決めた後)。
    #[save(1)]
    Open {
        /// 名前があるか。
        #[save(1)]
        named: bool,
    },
    /// mmioClose。
    #[save(2)]
    Close {
        /// 旗。
        #[save(1)]
        flags: u32,
    },
    /// mmioRead。
    #[save(3)]
    Read {
        /// 読む先。
        #[save(1)]
        to: u32,
        /// 数。
        #[save(2)]
        count: u32,
    },
    /// mmioWrite。
    #[save(4)]
    Write {
        /// 書く元。
        #[save(1)]
        from: u32,
        /// 数。
        #[save(2)]
        count: u32,
    },
    /// mmioSeek。
    #[save(5)]
    Seek {
        /// 動く量。
        #[save(1)]
        offset: u32,
        /// 元。
        #[save(2)]
        origin: u32,
    },
    /// mmioFlush。
    #[save(6)]
    Flush {
        /// 旗。
        #[save(1)]
        flags: u32,
    },
    /// mmioSetBuffer。
    #[save(7)]
    SetBuffer {
        /// 新しい入れ物。
        #[save(1)]
        buffer: u32,
        /// 大きさ。
        #[save(2)]
        size: u32,
    },
    /// mmioAdvance。
    #[save(8)]
    Advance {
        /// 呼び手の MMIOINFO の番地と中身。
        #[save(1)]
        given: Option<(u32, File)>,
        /// 旗。
        #[save(2)]
        flags: u32,
    },
    /// mmioDescend。
    #[save(9)]
    Descend {
        /// MMCKINFO の番地。
        #[save(1)]
        at: u32,
        /// 親。
        #[save(2)]
        parent: Option<Chunk>,
        /// 探し方。
        #[save(3)]
        find: Find,
    },
    /// mmioAscend。
    #[save(10)]
    Ascend {
        /// MMCKINFO の番地。
        #[save(1)]
        at: u32,
        /// その中身。
        #[save(2)]
        chunk: Chunk,
    },
    /// mmioCreateChunk。
    #[save(11)]
    CreateChunk {
        /// MMCKINFO の番地。
        #[save(1)]
        at: u32,
        /// 旗。
        #[save(2)]
        flags: u32,
    },
    /// mmioSendMessage。
    #[save(12)]
    Send {
        /// 知らせ。
        #[save(1)]
        message: u32,
        /// 一つ目の引数。
        #[save(2)]
        first: u32,
        /// 二つ目の引数。
        #[save(3)]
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
