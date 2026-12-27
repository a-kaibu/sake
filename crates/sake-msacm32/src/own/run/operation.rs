//! ドライバの手続きへ頼む仕事の種類と、終わったもの。

use sake_save::Save;
use super::super::flow::{Beginning, Begun, Head};
use super::super::manage::Suggestion;
use super::super::script::Whom;
use super::super::Buffers;
use sake::win::leaf::Departure;
use crate::needs::Text;
use crate::stream;
use super::*;

/// 進める手順。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(crate) enum Operation {
    /// acmDriverAddA/W。
    #[save(1)]
    Add {
        /// 足した順の番号と、受け手。
        #[save(1)]
        serial: u32,
        #[save(2)]
        whom: Whom,
        /// 全てのプロセスの駆動部として足すか。
        #[save(3)]
        global: bool,
        /// 他の駆動部。
        #[save(4)]
        others: Vec<Whom>,
        /// HACMDRIVERID を書く先。
        #[save(5)]
        out: u32,
        /// 関数の文字の種類。
        #[save(6)]
        kind: Text,
    },
    /// acmDriverRemove。
    #[save(2)]
    Remove {
        /// 番号と受け手。
        #[save(1)]
        serial: u32,
        #[save(2)]
        whom: Whom,
        /// 後で知らせる他の駆動部。
        #[save(3)]
        others: Option<Vec<Whom>>,
    },
    /// 並びを確かめて入れ替えた知らせ。
    #[save(3)]
    Refresh {
        /// 全ての駆動部。並びの順。
        #[save(1)]
        everyone: Vec<Whom>,
        /// 続き。
        #[save(2)]
        then: Refreshed,
    },
    /// プロセスの終わりの片付け。
    #[save(4)]
    Leave {
        /// 全ての駆動部。並びの順。
        #[save(1)]
        everyone: Vec<Whom>,
        /// 片付けた後の続き。
        #[save(2)]
        departure: Departure,
    },
    /// acmDriverOpen。
    #[save(5)]
    Open {
        /// 番号と受け手。
        #[save(1)]
        serial: u32,
        #[save(2)]
        whom: Whom,
        /// HACMDRIVER を書く先。
        #[save(3)]
        out: u32,
    },
    /// acmDriverClose。
    #[save(6)]
    Close {
        /// HACMDRIVER と受け手。
        #[save(1)]
        handle: u32,
        #[save(2)]
        whom: Whom,
    },
    /// acmDriverDetailsA/W。
    #[save(7)]
    Details {
        /// 受け手。
        #[save(1)]
        whom: Whom,
        /// 説明の fdwSupport に足す印。
        #[save(2)]
        local: u32,
        /// 写す先と、写すバイト数と、文字の種類。
        #[save(3)]
        out: u32,
        #[save(4)]
        size: u32,
        #[save(5)]
        kind: Text,
    },
    /// acmFormatTagDetailsA/W。
    #[save(8)]
    Tag {
        /// 受け手。
        #[save(1)]
        whom: Whom,
        /// dwFormatTagIndex と dwFormatTag と fdwDetails。
        #[save(2)]
        index: u32,
        #[save(3)]
        tag: u32,
        #[save(4)]
        flags: u32,
        /// 写す先と文字の種類。
        #[save(5)]
        out: u32,
        #[save(6)]
        kind: Text,
    },
    /// acmFormatSuggest。
    #[save(9)]
    Suggest(#[save(1)] Suggestion),
    /// acmStreamOpen。
    #[save(10)]
    Begin {
        /// 開く引数。
        #[save(1)]
        asked: Beginning,
        /// acmStreamOpen の引数。
        #[save(2)]
        args: stream::OpenArgs,
    },
    /// acmStreamSize。
    #[save(11)]
    Size {
        /// 流れ。
        #[save(1)]
        begun: Begun,
        /// バイト数と、先から元を聞くか。
        #[save(2)]
        bytes: u32,
        #[save(3)]
        back: bool,
        /// 書く先。
        #[save(4)]
        out: u32,
    },
    /// acmStreamPrepareHeader。
    #[save(12)]
    Prepare {
        /// HACMSTREAM と流れと頭。
        #[save(1)]
        handle: u32,
        #[save(2)]
        begun: Begun,
        #[save(3)]
        head: Head,
    },
    /// acmStreamConvert。
    #[save(13)]
    Convert {
        /// 流れと頭と旗。
        #[save(1)]
        begun: Begun,
        #[save(2)]
        head: Head,
        #[save(3)]
        flags: u32,
    },
    /// acmStreamUnprepareHeader。
    #[save(14)]
    Unprepare {
        /// HACMSTREAM と流れと頭。
        #[save(1)]
        handle: u32,
        #[save(2)]
        begun: Begun,
        #[save(3)]
        head: Head,
        /// 用意したときの元と先。
        #[save(4)]
        before: Buffers,
    },
    /// acmStreamClose。
    #[save(15)]
    End {
        /// HACMSTREAM と流れ。
        #[save(1)]
        handle: u32,
        #[save(2)]
        begun: Begun,
    },
}

impl Operation {
    /// 呼ばれた関数の名前。
    pub(super) const fn api(&self) -> &'static str {
        match self {
            Operation::Add { kind: Text::Ansi, .. } => "acmDriverAddA",
            Operation::Add { kind: Text::Wide, .. } => "acmDriverAddW",
            Operation::Remove { .. } => "acmDriverRemove",
            Operation::Refresh { then: Refreshed::Enum { .. }, .. } => "acmDriverEnum",
            Operation::Refresh { then: Refreshed::Priority { .. }, .. } => "acmMetrics",
            Operation::Leave { .. } => "ExitProcess",
            Operation::Open { .. } => "acmDriverOpen",
            Operation::Close { .. } => "acmDriverClose",
            Operation::Details { kind: Text::Ansi, .. } => "acmDriverDetailsA",
            Operation::Details { kind: Text::Wide, .. } => "acmDriverDetailsW",
            Operation::Tag { kind: Text::Ansi, .. } => "acmFormatTagDetailsA",
            Operation::Tag { kind: Text::Wide, .. } => "acmFormatTagDetailsW",
            Operation::Suggest(_) => "acmFormatSuggest",
            Operation::Begin { .. } => "acmStreamOpen",
            Operation::Size { .. } => "acmStreamSize",
            Operation::Prepare { .. } => "acmStreamPrepareHeader",
            Operation::Convert { .. } => "acmStreamConvert",
            Operation::Unprepare { .. } => "acmStreamUnprepareHeader",
            Operation::End { .. } => "acmStreamClose",
        }
    }
}
