//! ゲストのオブジェクトの関数を呼んだ続きの形。

use sake_save::Save;

use super::{Home, Mark};

/// 受け渡しを作る途中の仕事。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 渡すオブジェクト。
    #[save(1)]
    pub object: u32,
    /// 口の IID。
    #[save(2)]
    pub iid: [u8; 16],
    /// MSHLFLAGS。
    #[save(3)]
    pub flags: u32,
    /// 書く流れ。
    #[save(4)]
    pub stream: u32,
    /// CoMarshalInterThreadInterfaceInStream の出力先。
    #[save(5)]
    pub out: Option<u32>,
    /// 持つアパートメント。
    #[save(6)]
    pub home: Home,
}

/// ゲストのオブジェクトの関数を呼んだ後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// IMarshal を尋ねた。
    #[save(1)]
    AskedMarshal(#[save(1)] Job),
    /// IUnknown を尋ねた。
    #[save(2)]
    AskedIdentity(#[save(1)] Job),
    /// 口を尋ねた。
    #[save(3)]
    AskedFace {
        /// 仕事。
        #[save(1)]
        job: Job,
        /// IUnknown のポインタ。
        #[save(2)]
        identity: u32,
    },
    /// 口の参照をもう一つ取った。
    #[save(4)]
    Added {
        /// 仕事。
        #[save(1)]
        job: Job,
        /// IUnknown のポインタ。
        #[save(2)]
        identity: u32,
        /// 口のポインタ。
        #[save(3)]
        pointer: u32,
    },
    /// 取り出しの QueryInterface が戻った。
    #[save(5)]
    Unmarshaled(#[save(1)] Mark),
}
