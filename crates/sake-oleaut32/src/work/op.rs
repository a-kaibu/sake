//! 走る仕事の種類と、呼び出し元の API。

use sake_save::Save;
use crate::safearray::{Array, redim};
use crate::variant;

/// 処理の一つの手順。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub(crate) enum Op {
    /// オブジェクトの AddRef (0 は何もしない)。
    Keep(u32),
    /// オブジェクトの Release (0 は何もしない)。
    Release(u32),
    /// BSTR を放す (NULL は何もしない)。
    FreeText(u32),
    /// 語を書く。
    Word {
        /// 書く番地。
        at: u32,
        /// 書く値。
        word: u32,
    },
    /// VARIANT の種類だけを書く。
    Kind {
        /// VARIANT の番地。
        at: u32,
        /// 種類。
        kind: u16,
    },
    /// VARIANT を空にする。
    Clear {
        /// VARIANT の番地。
        at: u32,
        /// 空にできない VARIANT を、断らずにそのまま残すか (配列を放すとき)。
        quiet: bool,
    },
    /// 空の VARIANT へ写す。
    Place {
        /// 行き先の VARIANT の番地。
        to: u32,
        /// 元の VARIANT の番地。
        from: u32,
    },
    /// 参照の先を、空の VARIANT へ写す。
    Follow {
        /// 行き先の VARIANT の番地。
        to: u32,
        /// 参照の種類と番地。
        from: variant::Reference,
        /// VARIANT の参照の先か (もう一度は辿らない)。
        nested: bool,
    },
    /// 出来上がった VARIANT の四語を、空にした行き先へ書く。
    Store {
        /// 行き先の VARIANT の番地。
        to: u32,
        /// 書く四語。
        words: [u32; 4],
    },
    /// 書かなかった VARIANT の四語の持つものを放す。
    Drop([u32; 4]),
    /// オブジェクトに別のインターフェースを頼み、番地 `to` の VARIANT へ書く。
    Ask {
        /// 頼むオブジェクト。
        object: u32,
        /// 頼むインターフェースの種類。
        kind: u16,
        /// 行き先の VARIANT の番地。
        to: u32,
    },
    /// 配列の要素を順に進める。
    Elements(sake_oleaut32_core::descriptor::Elements),
    /// 要素を放し終えた配列のデータを放し、`whole` なら記述も放す。
    Finish {
        /// 配列。
        array: Array,
        /// データのバイトの数。
        bytes: u32,
        /// 記述も放すか。
        whole: bool,
    },
    /// 減らす要素を放し終えた配列を作り直す。
    Resize(redim::Change),
    /// 番地 `out` へ、作り終えた配列を書く。
    Made {
        /// 作った配列。
        array: u32,
        /// 出力の番地。
        out: u32,
    },
    /// 作りかけの配列を放し、番地 `out` へ NULL を書く。
    Discard {
        /// 作りかけの配列。
        array: u32,
        /// 出力の番地。
        out: u32,
    },
    /// 配列の錠を一つ外す。
    Unlock(u32),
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
    VariantClear,
    /// VariantCopy。
    VariantCopy,
    /// VariantCopyInd。
    VariantCopyInd,
    /// VariantChangeType。
    VariantChangeType,
    /// VariantChangeTypeEx。
    VariantChangeTypeEx,
    /// SafeArrayRedim。
    SafeArrayRedim,
    /// SafeArrayDestroy。
    SafeArrayDestroy,
    /// SafeArrayDestroyData。
    SafeArrayDestroyData,
    /// SafeArrayGetElement。
    SafeArrayGetElement,
    /// SafeArrayPutElement。
    SafeArrayPutElement,
    /// SafeArrayCopy。
    SafeArrayCopy,
    /// SafeArrayCopyData。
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
