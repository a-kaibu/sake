//! ドライバの手続きへ頼む仕事の種類と、終わったもの。

use sake_save::Save;
use super::super::flow::{Beginning, Begun, Head};
use super::super::manage::Suggestion;
use sake_msacm32_core::script::Whom;
use super::super::Buffers;
use sake::win::leaf::Departure;
use crate::needs::Text;
use crate::stream;
use super::*;

/// 進める手順。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(crate) enum Operation {
    /// acmDriverAddA/W。
    Add {
        /// 足した順の番号と、受け手。
        serial: u32,
        whom: Whom,
        /// 全てのプロセスの駆動部として足すか。
        global: bool,
        /// 他の駆動部。
        others: Vec<Whom>,
        /// HACMDRIVERID を書く先。
        out: u32,
        /// 関数の文字の種類。
        kind: Text,
    },
    /// acmDriverRemove。
    Remove {
        /// 番号と受け手。
        serial: u32,
        whom: Whom,
        /// 後で知らせる他の駆動部。
        others: Option<Vec<Whom>>,
    },
    /// 並びを確かめて入れ替えた知らせ。
    Refresh {
        /// 全ての駆動部。並びの順。
        everyone: Vec<Whom>,
        /// 続き。
        then: Refreshed,
    },
    /// プロセスの終わりの片付け。
    Leave {
        /// 全ての駆動部。並びの順。
        everyone: Vec<Whom>,
        /// 片付けた後の続き。
        departure: Departure,
    },
    /// acmDriverOpen。
    Open {
        /// 番号と受け手。
        serial: u32,
        whom: Whom,
        /// HACMDRIVER を書く先。
        out: u32,
    },
    /// acmDriverClose。
    Close {
        /// HACMDRIVER と受け手。
        handle: u32,
        whom: Whom,
    },
    /// acmDriverDetailsA/W。
    Details {
        /// 受け手。
        whom: Whom,
        /// 説明の fdwSupport に足す印。
        local: u32,
        /// 写す先と、写すバイト数と、文字の種類。
        out: u32,
        size: u32,
        kind: Text,
    },
    /// acmFormatTagDetailsA/W。
    Tag {
        /// 受け手。
        whom: Whom,
        /// dwFormatTagIndex と dwFormatTag と fdwDetails。
        index: u32,
        tag: u32,
        flags: u32,
        /// 写す先と文字の種類。
        out: u32,
        kind: Text,
    },
    /// acmFormatSuggest。
    Suggest(Suggestion),
    /// acmStreamOpen。
    Begin {
        /// 開く引数。
        asked: Beginning,
        /// acmStreamOpen の引数。
        args: stream::OpenArgs,
    },
    /// acmStreamSize。
    Size {
        /// 流れ。
        begun: Begun,
        /// バイト数と、先から元を聞くか。
        bytes: u32,
        back: bool,
        /// 書く先。
        out: u32,
    },
    /// acmStreamPrepareHeader。
    Prepare {
        /// HACMSTREAM と流れと頭。
        handle: u32,
        begun: Begun,
        head: Head,
    },
    /// acmStreamConvert。
    Convert {
        /// 流れと頭と旗。
        begun: Begun,
        head: Head,
        flags: u32,
    },
    /// acmStreamUnprepareHeader。
    Unprepare {
        /// HACMSTREAM と流れと頭。
        handle: u32,
        begun: Begun,
        head: Head,
        /// 用意したときの元と先。
        before: Buffers,
    },
    /// acmStreamClose。
    End {
        /// HACMSTREAM と流れ。
        handle: u32,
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
