//! 走る仕事の種類と、呼び出し元の API。

use sake_save::Save;
use crate::safearray::{Array, redim};
use crate::variant;

/// 処理の一つの手順。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub(crate) enum Op {
    /// オブジェクトの AddRef (0 は何もしない)。
    #[save(1)]
    Keep(#[save(1)] u32),
    /// オブジェクトの Release (0 は何もしない)。
    #[save(2)]
    Release(#[save(1)] u32),
    /// BSTR を放す (NULL は何もしない)。
    #[save(3)]
    FreeText(#[save(1)] u32),
    /// 語を書く。
    #[save(4)]
    Word {
        /// 書く番地。
        #[save(1)]
        at: u32,
        /// 書く値。
        #[save(2)]
        word: u32,
    },
    /// VARIANT の種類だけを書く。
    #[save(5)]
    Kind {
        /// VARIANT の番地。
        #[save(1)]
        at: u32,
        /// 種類。
        #[save(2)]
        kind: u16,
    },
    /// VARIANT を空にする。
    #[save(6)]
    Clear {
        /// VARIANT の番地。
        #[save(1)]
        at: u32,
        /// 空にできない VARIANT を、断らずにそのまま残すか (配列を放すとき)。
        #[save(2)]
        quiet: bool,
    },
    /// 空の VARIANT へ写す。
    #[save(7)]
    Place {
        /// 行き先の VARIANT の番地。
        #[save(1)]
        to: u32,
        /// 元の VARIANT の番地。
        #[save(2)]
        from: u32,
    },
    /// 参照の先を、空の VARIANT へ写す。
    #[save(8)]
    Follow {
        /// 行き先の VARIANT の番地。
        #[save(1)]
        to: u32,
        /// 参照の種類と番地。
        #[save(2)]
        from: variant::Reference,
        /// VARIANT の参照の先か (もう一度は辿らない)。
        #[save(3)]
        nested: bool,
    },
    /// 出来上がった VARIANT の四語を、空にした行き先へ書く。
    #[save(9)]
    Store {
        /// 行き先の VARIANT の番地。
        #[save(1)]
        to: u32,
        /// 書く四語。
        #[save(2)]
        words: [u32; 4],
    },
    /// 書かなかった VARIANT の四語の持つものを放す。
    #[save(10)]
    Drop(#[save(1)] [u32; 4]),
    /// オブジェクトに別のインターフェースを頼み、番地 `to` の VARIANT へ書く。
    #[save(11)]
    Ask {
        /// 頼むオブジェクト。
        #[save(1)]
        object: u32,
        /// 頼むインターフェースの種類。
        #[save(2)]
        kind: u16,
        /// 行き先の VARIANT の番地。
        #[save(3)]
        to: u32,
    },
    /// 配列の要素を順に進める。
    #[save(12)]
    Elements(#[save(1)] sake_oleaut32_core::descriptor::Elements),
    /// 要素を放し終えた配列のデータを放し、`whole` なら記述も放す。
    #[save(13)]
    Finish {
        /// 配列。
        #[save(1)]
        array: Array,
        /// データのバイトの数。
        #[save(2)]
        bytes: u32,
        /// 記述も放すか。
        #[save(3)]
        whole: bool,
    },
    /// 減らす要素を放し終えた配列を作り直す。
    #[save(14)]
    Resize(#[save(1)] redim::Change),
    /// 番地 `out` へ、作り終えた配列を書く。
    #[save(15)]
    Made {
        /// 作った配列。
        #[save(1)]
        array: u32,
        /// 出力の番地。
        #[save(2)]
        out: u32,
    },
    /// 作りかけの配列を放し、番地 `out` へ NULL を書く。
    #[save(16)]
    Discard {
        /// 作りかけの配列。
        #[save(1)]
        array: u32,
        /// 出力の番地。
        #[save(2)]
        out: u32,
    },
    /// 配列の錠を一つ外す。
    #[save(17)]
    Unlock(#[save(1)] u32),
}

impl Op {
    /// 処理が失敗したときに、この手順の代わりに進める手順。
    ///
    /// # 契約
    /// - 拒む: 後始末の要らない手順なら `None`
    /// - 後: 錠は外し、作りかけの配列は放す @kani(oleaut_work_failure)
    pub(super) const fn on_failure(self) -> Option<Op> {
        match self {
            Op::Made { array, out } | Op::Discard { array, out } => Some(Op::Discard { array, out }),
            Op::Unlock(array) => Some(Op::Unlock(array)),
            Op::Store { words, .. } | Op::Drop(words) => Some(Op::Drop(words)),
            Op::Keep(_)
            | Op::Release(_)
            | Op::FreeText(_)
            | Op::Word { .. }
            | Op::Kind { .. }
            | Op::Clear { .. }
            | Op::Place { .. }
            | Op::Follow { .. }
            | Op::Ask { .. }
            | Op::Elements(_)
            | Op::Finish { .. }
            | Op::Resize(_) => None,
        }
    }
}

/// 途中でゲストを呼びうる API。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub(crate) enum Called {
    /// VariantClear。
    #[save(1)]
    VariantClear,
    /// VariantCopy。
    #[save(2)]
    VariantCopy,
    /// VariantCopyInd。
    #[save(3)]
    VariantCopyInd,
    /// VariantChangeType。
    #[save(4)]
    VariantChangeType,
    /// VariantChangeTypeEx。
    #[save(5)]
    VariantChangeTypeEx,
    /// SafeArrayRedim。
    #[save(6)]
    SafeArrayRedim,
    /// SafeArrayDestroy。
    #[save(7)]
    SafeArrayDestroy,
    /// SafeArrayDestroyData。
    #[save(8)]
    SafeArrayDestroyData,
    /// SafeArrayGetElement。
    #[save(9)]
    SafeArrayGetElement,
    /// SafeArrayPutElement。
    #[save(10)]
    SafeArrayPutElement,
    /// SafeArrayCopy。
    #[save(11)]
    SafeArrayCopy,
    /// SafeArrayCopyData。
    #[save(12)]
    SafeArrayCopyData,
}

impl Called {
    /// API の名前。
    pub(super) const fn name(self) -> &'static str {
        match self {
            Called::VariantClear => "VariantClear",
            Called::VariantCopy => "VariantCopy",
            Called::VariantCopyInd => "VariantCopyInd",
            Called::VariantChangeType => "VariantChangeType",
            Called::VariantChangeTypeEx => "VariantChangeTypeEx",
            Called::SafeArrayRedim => "SafeArrayRedim",
            Called::SafeArrayDestroy => "SafeArrayDestroy",
            Called::SafeArrayDestroyData => "SafeArrayDestroyData",
            Called::SafeArrayGetElement => "SafeArrayGetElement",
            Called::SafeArrayPutElement => "SafeArrayPutElement",
            Called::SafeArrayCopy => "SafeArrayCopy",
            Called::SafeArrayCopyData => "SafeArrayCopyData",
        }
    }
}
