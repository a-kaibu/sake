//! 流れへの呼び出しと答え。

use sake_save::Save;

/// 流れへの次の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// QueryInterface(iid)。
    Query {
        /// 尋ねるインターフェイス。
        iid: [u8; 16],
    },
    /// AddRef。デコーダーの持つ参照。
    AddRef,
    /// Release。作れなかったので参照を返す。
    Release,
    /// Seek(0, STREAM_SEEK_CUR)。位置を受け取る。
    Here,
    /// Seek(at, STREAM_SEEK_SET)。位置の受け取り先は NULL。
    Back {
        /// 行き先。
        at: u64,
    },
    /// Seek(at, STREAM_SEEK_SET)。位置を受け取る。
    Go {
        /// 行き先。
        at: u64,
    },
    /// Read(len)。
    Read {
        /// 読む大きさ。
        len: u32,
    },
    /// Stat(STATFLAG_NONAME)。
    Stat,
}

/// 呼び出しの答え。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    /// 返った HRESULT。
    pub result: u32,
    /// Here なら位置、Stat なら大きさ。ほかの呼び出しでは使わない。
    pub value: u64,
    /// Read が書いたバイト。
    pub bytes: Vec<u8>,
}

/// 読んだ塊。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Chunk {
    /// 流れの中の、塊の位置。
    #[save(1)]
    pub at: u64,
    /// 長さと名前。
    #[save(2)]
    pub header: [u8; 8],
    /// 見出しの後の、読めたバイト (中身と CRC)。読まなければ空。
    #[save(3)]
    pub body: Vec<u8>,
}
