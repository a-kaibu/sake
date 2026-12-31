//! 操作の結果と、受け付けない理由。

use super::{Action, Rgb, Sends, Target, Wiring};
use crate::appkit::fonts::Face;

/// ボタンを押した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// ボタンでない。
    NotButton,
    /// 混在のスイッチ。押した後は測っていない。
    Mixed,
    /// 押せて、これを送る。
    Sends(Sends),
}

/// 名指しで押した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    /// ボタンの動作を送る。
    Send {
        /// 相手。
        target: Target,
        /// セレクタ。
        action: Action,
        /// 押したボタンの番地。
        sender: u64,
    },
    /// 相手の無い動作を、応答の連なりの受けるものに送る。
    Chain {
        /// セレクタ。
        action: Action,
        /// 操作した部品の番地。
        sender: u64,
    },
    /// シートのボタンが押された。そのシートの持つブロックに答えを渡して、シートを外す。
    Answer {
        /// シートの付いた窓。
        window: u64,
        /// `NSModalResponse`。
        code: u64,
    },
    /// 色のパネルで色を選んだ。`changeColor:` を主な窓の応答の連なりに送る。
    Picked(Rgb),
    /// フォントのパネルで書体を選んだ。`changeFont:` を主な窓の応答の連なりに送る。
    Chose(Face),
    /// 欄が入力先になった。
    Focused,
    /// 動作の無いボタンで、何も起きない。
    Nothing,
}

impl Pressed {
    /// 部品 `sender` が `wiring` で送るもの。
    pub(super) const fn from_sends(sends: Sends, wiring: Wiring, sender: u64) -> Self {
        match sends {
            Sends::To(target, action) => Self::Send { target, action, sender },
            Sends::Chain => Self::Chain { action: Action(wiring.action), sender },
            Sends::Nothing => Self::Nothing,
        }
    }
}

/// 操作できない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// その番号の部品が無いか、押せる部品でない。
    NotPressable,
    /// 入力先の欄が無い。
    NoFocus,
    /// 打った文字の入る所を測っていない。
    Caret,
    /// 混在のスイッチを押す形は測っていない。
    Mixed,
    /// 中身を置き換えられる欄でない。
    NotEditable,
    /// スライダーの値が数でない。
    NotNumber,
    /// 色の欄に入れた文字の扱いを測っていない。
    NotColor,
    /// 測っていない選び方。
    Unmeasured,
    /// 走っているパネルの外の部品。
    BehindModal,
    /// 今は押せないボタンか、選べない項目。
    Disabled,
    /// シートの付いた窓の部品。
    BehindSheet,
    /// 一覧が開いている間の、一覧の項目でない部品。
    ListOpen,
    /// メニューが開いている間の、メニューの項目でない部品。
    MenuOpen,
}
