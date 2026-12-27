//! 型を隠して持つ、保存できる値 ([`Kept`])。
//!
//! 途中で止まった関数の続きは関数ごとに型が違う。どの型も同じ場所に積めるように型を隠し、書くのは保存するときだけにする。

use core::any::Any;
use core::fmt::Debug;

use sake_save::{LoadError, Save};

#[cfg(test)]
mod tests;

/// 隠せる値。
trait Value: Any + Debug {
    /// 書いた形。
    fn written(&self) -> Vec<u8>;

    /// 写し。
    fn copied(&self) -> Box<dyn Value>;

    /// 元の型へ戻すために渡す。
    fn into_any(self: Box<Self>) -> Box<dyn Any>;
}

impl<N: Save + Clone + Debug + 'static> Value for N {
    fn written(&self) -> Vec<u8> {
        sake_save::write(self)
    }

    fn copied(&self) -> Box<dyn Value> {
        Box::new(self.clone())
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

/// 型を隠した値。取り出すには、入れたときの型を名指す。
#[derive(Debug)]
pub struct Kept(Box<dyn Value>);

impl Kept {
    /// 値 `value` を持つ。
    pub fn new<N: Save + Clone + Debug + 'static>(value: N) -> Self {
        Self(Box::new(value))
    }

    /// 書いた形。
    #[must_use]
    pub fn written(&self) -> Vec<u8> {
        self.0.written()
    }

    /// 書いた形 `bytes` を、型 `N` の値として読む。
    ///
    /// # Errors
    ///
    /// 型の形でない。
    pub fn read<N: Save + Clone + Debug + 'static>(bytes: &[u8]) -> Result<Self, LoadError> {
        sake_save::read::<N>(bytes).map(Self::new)
    }

    /// 型 `N` の値を取り出す。入れたときの型でなければ `None`。
    #[must_use]
    pub fn take<N: 'static>(self) -> Option<N> {
        self.0.into_any().downcast::<N>().ok().map(|value| *value)
    }
}

impl Clone for Kept {
    fn clone(&self) -> Self {
        Self((*self.0).copied())
    }
}

/// 書いた形が同じなら等しい。
impl PartialEq for Kept {
    fn eq(&self, other: &Self) -> bool {
        self.written() == other.written()
    }
}

impl Eq for Kept {}
