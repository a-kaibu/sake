//! オブジェクトの面を見せる頼み。区画を取り、仮想関数の表を置くのは殻。

use sake_winapi::step::Ask;

use super::Kind;
use crate::faces::Face;
use crate::lives::Id;

/// 面を見せる相手。
#[derive(Debug)]
pub enum Which {
    /// すでにあるオブジェクト。
    Known(Id),
    /// 新しく作るオブジェクト。
    New {
        /// 種類と状態。
        kind: Box<Kind>,
        /// 見せる参照を一つずつ持つ持ち主。
        parents: Vec<Id>,
        /// 内の参照を一つずつ持つ相手。
        held: Vec<Id>,
    },
}

/// 見せる参照を一つ増やして (新しいオブジェクトは参照 1 で作って)、面 `face` の番地を受け取る頼み。
#[derive(Debug)]
pub struct Making {
    /// 相手。
    pub which: Which,
    /// 初めに番地を作る面。
    pub face: Face,
    /// 答えにする別の面。無ければ `face` の番地を答える。
    pub then: Option<Face>,
}

impl Ask for Making {
    type Reply = u32;
}
