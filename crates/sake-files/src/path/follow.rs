//! シンボリックリンクをたどるか。

use crate::tree::End;

/// 名前の最後がシンボリックリンクのとき、どちらを相手にするか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Links {
    /// リンクの指すもの。
    Follow,
    /// リンクそのもの。
    Keep,
}

impl Links {
    /// 名前の最後の引き方。
    pub(crate) const fn end(self) -> End {
        match self {
            Links::Follow => End::Follow,
            Links::Keep => End::Keep,
        }
    }
}
