//! ゲストのオブジェクトの関数を呼んだ続きの形。

use sake_save::Save;

use super::{Home, Mark};

/// 受け渡しを作る途中の仕事。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 渡すオブジェクト。
    pub object: u32,
    /// 口の IID。
    pub iid: [u8; 16],
    /// MSHLFLAGS。
    pub flags: u32,
    /// 書く流れ。
    pub stream: u32,
    /// CoMarshalInterThreadInterfaceInStream の出力先。
    pub out: Option<u32>,
    /// 持つアパートメント。
    pub home: Home,
}

/// ゲストのオブジェクトの関数を呼んだ後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// IMarshal を尋ねた。
    AskedMarshal(Job),
    /// IUnknown を尋ねた。
    AskedIdentity(Job),
    /// 口を尋ねた。
    AskedFace {
        /// 仕事。
        job: Job,
        /// IUnknown のポインタ。
        identity: u32,
    },
    /// 口の参照をもう一つ取った。
    Added {
        /// 仕事。
        job: Job,
        /// IUnknown のポインタ。
        identity: u32,
        /// 口のポインタ。
        pointer: u32,
    },
    /// 取り出しの QueryInterface が戻った。
    Unmarshaled(Mark),
}
