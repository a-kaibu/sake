//! 型を隠して持つ、保存できる値 ([`Kept`])。
//!
//! 途中で止まった関数の続きは関数ごとに型が違う。どの型も同じ場所に積めるように型を隠し、書くのは保存するときだけにする。

use core::any::Any;
use core::fmt::{Debug, Formatter};

use sake_save::{LoadError, Save};

#[cfg(test)]
mod tests;

/// 隠せる値。
trait Value: Any {
    /// 書いた形。
    fn written(&self) -> Vec<u8>;

    /// 写し。
    fn copied(&self) -> Box<dyn Value>;

    /// 元の型へ戻すために渡す。
    fn into_any(self: Box<Self>) -> Box<dyn Any>;
}

impl<N: Save + Clone + 'static> Value for N {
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
pub struct Kept(Box<dyn Value>);

/// 型は隠れているので、書いた形を出す。型ごとの表示を持たせると、続きの型の分だけ配る wasm が大きくなる。
impl Debug for Kept {
    fn fmt(&self, out: &mut Formatter<'_>) -> core::fmt::Result {
        out.debug_tuple("Kept").field(&self.written()).finish()
    }
}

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
