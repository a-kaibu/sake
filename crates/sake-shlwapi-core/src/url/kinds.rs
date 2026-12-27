//! URL の規則が受け渡す型。

use super::*;

/// 列の範囲 (`from` から `to` の前まで)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// 初めの位置。
    pub from: usize,
    /// 終わりの次の位置。
    pub to: usize,
}

impl Span {
    /// 列 `text` の中の、この範囲の単位 (列の外なら空)。
    #[must_use]
    pub fn of(self, text: &[u16]) -> &[u16] {
        text.get(self.from..self.to).absent_default(Absent::PastEnd)
    }
}

/// UrlGetPart の部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// URL_PART_SCHEME。
    Scheme,
    /// URL_PART_HOSTNAME。
    Host,
    /// URL_PART_USERNAME。
    User,
    /// URL_PART_PASSWORD。
    Password,
    /// URL_PART_PORT。
    Port,
    /// URL_PART_QUERY。
    Query,
}

/// 部分が無い理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 宛先を持たない URL (E_FAIL)。
    Fail,
    /// 宛先にその部分が無い (E_INVALIDARG)。
    Absent,
}

/// スキームの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// file。宛先はサーバーの名前だけ。
    File,
    /// 宛先に名前・合言葉・番号を持つスキーム。
    Hosted,
    /// 続きの全てが一つの値で、問い合わせを持たないスキーム。
    Opaque,
    /// 他。
    Other,
}

/// UrlApplyScheme の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applied {
    /// 付けない (S_FALSE)。
    Kept,
    /// `scheme` を前に付け、元の列の `skip` から後ろを続ける。
    Prefixed {
        /// 付ける列。
        scheme: &'static str,
        /// 飛ばす単位の数。
        skip: usize,
    },
    /// 元の列の `skip` から後ろのファイルの名前を file の URL にする。
    File {
        /// 飛ばす単位の数。
        skip: usize,
    },
}

/// ファイルの名前の一文字の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spelled {
    /// 書かない。
    Dropped,
    /// そのまま (`\` は `/` にしたもの)。
    Plain(u16),
    /// `%` と 16 進二桁。
    Percent(u8),
}
