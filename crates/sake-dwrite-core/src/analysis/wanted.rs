//! 文字の分析が殻へ頼む、渡し手と受け手の呼び出し。

use sake_winapi::step::Ask;

use super::bidi;

/// 殻への頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// 渡し手の GetTextBeforePosition。
    Before {
        /// 渡し手。
        source: u32,
        /// 位置。
        position: u32,
    },
    /// 渡し手の GetTextAtPosition。
    Text {
        /// 渡し手。
        source: u32,
        /// 位置。
        position: u32,
    },
    /// 受け手の SetScriptAnalysis。
    Script {
        /// 受け手。
        sink: u32,
        /// 区切りの初めの位置。
        position: u32,
        /// 区切りの長さ。
        length: u32,
        /// DWRITE_SCRIPT_ANALYSIS の 8 バイト。
        analysis: [u8; 8],
    },
    /// 渡し手の GetParagraphReadingDirection。
    Direction {
        /// 渡し手。
        source: u32,
    },
    /// 渡し手の GetLocaleName。
    Locale {
        /// 渡し手。
        source: u32,
        /// 尋ねる位置。
        position: u32,
    },
    /// 受け手の SetBidiLevel。
    Levels {
        /// 受け手。
        sink: u32,
        /// 区切りの初めの位置。
        position: u32,
        /// 区切りの長さ。
        length: u32,
        /// 階層。
        levels: bidi::Levels,
    },
    /// 渡し手の GetNumberSubstitution。
    Numbers {
        /// 渡し手。
        source: u32,
        /// 尋ねる位置。
        position: u32,
    },
    /// 受け手の SetNumberSubstitution。
    Substituted {
        /// 受け手。
        sink: u32,
        /// 範囲の初めの位置。
        position: u32,
        /// 範囲の長さ。
        length: u32,
        /// 置き換え。
        substitution: u32,
    },
    /// 渡し手の答えた置き換えの Release。
    Release {
        /// 置き換え。
        object: u32,
    },
    /// 受け手の SetLineBreakpoints。
    Set {
        /// 受け手。
        sink: u32,
        /// 範囲の初めの位置。
        position: u32,
        /// 範囲の長さ。
        length: u32,
        /// 単位ごとの折り返し。
        breakpoints: Vec<u8>,
    },
}

/// 呼んだ方法の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answered {
    /// 方法の返した値。
    pub result: u32,
    /// 出力先の区画の中身 (方法の引数の順)。
    pub contents: Vec<Vec<u8>>,
}

impl Ask for Wanted {
    type Reply = Answered;
}
