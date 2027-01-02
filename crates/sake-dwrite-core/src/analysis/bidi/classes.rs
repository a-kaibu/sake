//! 字の双方向の分類と括弧。

use crate::analysis::script::runs::{Kind, kind_of};

/// 双方向の分類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// 左から書く字。
    L,
    /// 右から書く字。
    R,
    /// アラビア文字。
    Al,
    /// 数字。
    En,
    /// 数字の符号。
    Es,
    /// 数字の単位。
    Et,
    /// アラビアの数字。
    An,
    /// 数字の区切り。
    Cs,
    /// 字に重なる印。
    Nsm,
    /// 無いものとして扱う字。
    Bn,
    /// 段落の区切り。
    B,
    /// 部分の区切り (タブ)。
    S,
    /// 空白。
    Ws,
    /// 他の中立の字。
    On,
    /// 左から右の埋め込み。
    Lre,
    /// 右から左の埋め込み。
    Rle,
    /// 左から右の上書き。
    Lro,
    /// 右から左の上書き。
    Rlo,
    /// 埋め込みと上書きの終わり。
    Pdf,
}

impl Class {
    /// 埋め込みか上書きの始まりか終わりの符号か。
    #[must_use]
    pub const fn is_code(self) -> bool {
        matches!(self, Self::Lre | Self::Rle | Self::Lro | Self::Rlo | Self::Pdf)
    }

    /// 段落の中の規則で、無いものとして扱うか。
    #[must_use]
    pub const fn is_removed(self) -> bool {
        self.is_code() || matches!(self, Self::Bn)
    }
}

include!(concat!(env!("OUT_DIR"), "/bidi_class_table.rs"));
include!(concat!(env!("OUT_DIR"), "/bidi_bracket_table.rs"));

/// 文字 `point` の分類。異体字の選択は、Windows では BN (Unicode では NSM)。
///
/// # 契約
/// - 後: 異体字の選択は BN、他は表の範囲の分類で、無ければ L @test(tests::a_point_has_the_class_of_the_range_holding_it) @test(sake::guests dwbdi::the_default_host_matches_windows)
#[must_use]
pub fn class_of(point: u32) -> Class {
    if kind_of(point) == Kind::Joiner {
        return Class::Bn;
    }
    let after = CLASSES.partition_point(|(_, last, _)| *last < point);
    match CLASSES.get(after) {
        Some((first, _, class)) if *first <= point => *class,
        Some(_) | None => Class::L,
    }
}

/// 文字 `point` が括弧なら、対の括弧と、開くか。
///
/// # 契約
/// - 後: 表にある括弧だけ `Some` @test(tests::brackets_come_in_pairs)
#[must_use]
pub fn bracket_of(point: u32) -> Option<(u32, bool)> {
    let at = BRACKETS.binary_search_by_key(&point, |(own, _, _)| *own).ok()?;
    BRACKETS.get(at).map(|(_, other, opens)| (*other, *opens))
}

#[cfg(test)]
mod tests;
