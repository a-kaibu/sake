//! 待つ呼び出しの、続きに書く形。

use sake_kernel32_core::handles::SocketKey;
use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use super::pieces::{Pieces, Report};
use super::select::Selection;
use crate::winsock::stream::{Failure, Filling};

/// 続ける呼び出し。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Call {
    /// `at` (ナノ秒) に理由 `failure` で失敗する接続。
    Connect {
        /// 失敗が分かる時刻。
        at: u64,
        /// 失敗の理由。
        failure: Failure,
    },
    /// 受け付け。
    Accept {
        /// 相手の番地の入れ物。
        name: Va,
        /// その長さの入れ物。
        length: Va,
    },
    /// 送り。
    Send {
        /// 中身。
        pieces: Pieces,
        /// 数の返し方。
        report: Report,
    },
    /// 受け。
    Receive {
        /// 入れ物。
        pieces: Pieces,
        /// 埋まり具合。
        filling: Filling,
        /// MSG_PEEK。
        keep: bool,
        /// 数の返し方。
        report: Report,
    },
    /// 集合を見る (select)。[`Waiting`] のソケットは集合の初めのもの。
    Select(Selection),
    /// UDP の受け。
    ReceiveFrom {
        /// 入れ物。
        pieces: Pieces,
        /// MSG_PEEK。
        keep: bool,
        /// 送り手の番地の入れ物 (0 なら書かない)。
        name: Va,
        /// その長さの入れ物。
        name_length: Va,
        /// 数の返し方。
        report: Report,
    },
    /// 呼ぶ側の返事を待つ、外への接続。
    Dialing,
}

/// 呼び出し一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Waiting {
    /// 呼び出したソケットの番号。
    pub socket: u32,
    /// そのソケットの通し番号。
    pub key: SocketKey,
    /// 続ける呼び出し。
    pub call: Call,
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 答える。
    Finish(Answer),
    /// 呼び出しを試す。
    Attempt(Waiting),
    /// 表が変わったので起こしてから、答える。
    Changed(Answer),
}
