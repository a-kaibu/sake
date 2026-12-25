//! 別に作った保存の全体を、中身に持つ欄。

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::any::Any;
use core::marker::PhantomData;

use crate::shape::{Shape, Shapes};
use crate::{Input, LoadError, Save, Writer, read_with, write};

/// `T` の保存 ([`write`])。読むのに要る表が揃ってから [`Nested::read_with`] で読む。バイト列と同じ形で書く。
#[derive(Debug)]
pub struct Nested<T> {
    bytes: Vec<u8>,
    of: PhantomData<fn() -> T>,
}

impl<T: Save> Nested<T> {
    /// `state` の保存。
    #[must_use]
    pub fn new(state: &T) -> Nested<T> {
        Nested { bytes: write(state), of: PhantomData }
    }

    /// 表 `tables` を渡して読む。
    ///
    /// # Errors
    ///
    /// [`read_with`] と同じ。
    pub fn read_with(&self, tables: &[&dyn Any]) -> Result<T, LoadError> {
        read_with(&self.bytes, tables)
    }
}

impl<T: Save> Save for Nested<T> {
    fn save(&self, out: &mut Writer) {
        self.bytes.save(out);
    }

    fn load(input: Input<'_>) -> Result<Nested<T>, LoadError> {
        Ok(Nested { bytes: Vec::load(input)?, of: PhantomData })
    }

    fn shape(shapes: &Shapes) -> Shape {
        Shape::Nested(Box::new(T::shape(shapes)))
    }
}
