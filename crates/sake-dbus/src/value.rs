//! 値。配列は要素の型を持つので、空でも署名が決まる。

use crate::Invalid;
use crate::names::ObjectPath;
use crate::signature::{Basic, Type};

/// 中に値を持たない値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Atom {
    /// `y`。
    Byte(u8),
    /// `b`。
    Boolean(bool),
    /// `n`。
    Int16(i16),
    /// `q`。
    Uint16(u16),
    /// `i`。
    Int32(i32),
    /// `u`。
    Uint32(u32),
    /// `x`。
    Int64(i64),
    /// `t`。
    Uint64(u64),
    /// IEEE 754 の 64 ビットの並び。
    Double(u64),
    /// `s`。
    String(String),
    /// `o`。
    ObjectPath(ObjectPath),
    /// 型の署名の値。
    Signature(Vec<Type>),
    /// 伝文に添えた記述子の番号。
    UnixFd(u32),
}

impl Atom {
    /// この値の型。
    #[must_use]
    pub const fn kind(&self) -> Basic {
        match self {
            Atom::Byte(_) => Basic::Byte,
            Atom::Boolean(_) => Basic::Boolean,
            Atom::Int16(_) => Basic::Int16,
            Atom::Uint16(_) => Basic::Uint16,
            Atom::Int32(_) => Basic::Int32,
            Atom::Uint32(_) => Basic::Uint32,
            Atom::Int64(_) => Basic::Int64,
            Atom::Uint64(_) => Basic::Uint64,
            Atom::Double(_) => Basic::Double,
            Atom::String(_) => Basic::String,
            Atom::ObjectPath(_) => Basic::ObjectPath,
            Atom::Signature(_) => Basic::Signature,
            Atom::UnixFd(_) => Basic::UnixFd,
        }
    }
}

/// 要素の型のそろった並び。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Array {
    element: Type,
    values: Vec<Value>,
}

impl Array {
    /// 型が `element` でない要素があれば作れない。
    pub fn new(element: Type, values: Vec<Value>) -> Result<Array, Invalid> {
        if values.iter().all(|value| value.fits(&element)) { Ok(Array { element, values }) } else { Err(Invalid::Mismatch) }
    }

    /// 要素の型。
    #[must_use]
    pub const fn element(&self) -> &Type {
        &self.element
    }

    /// 要素の並び。
    #[must_use]
    pub fn values(&self) -> &[Value] {
        &self.values
    }
}

/// 値。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// 中に値を持たない値。
    Atom(Atom),
    /// 配列。
    Array(Array),
    /// 構造体の欄の並び。
    Struct(Vec<Value>),
    /// 配列の中の、鍵と値の組。
    Entry(Atom, Box<Value>),
    /// 型を一緒に持つ値。
    Variant(Box<Value>),
}

impl Value {
    /// この値の型。
    #[must_use]
    pub fn kind(&self) -> Type {
        match self {
            Value::Atom(atom) => Type::Basic(atom.kind()),
            Value::Array(array) => Type::Array(Box::new(array.element.clone())),
            Value::Struct(fields) => Type::Struct(fields.iter().map(Value::kind).collect()),
            Value::Entry(key, value) => Type::Entry(key.kind(), Box::new(value.kind())),
            Value::Variant(_) => Type::Variant,
        }
    }

    fn fits(&self, wanted: &Type) -> bool {
        self.kind() == *wanted
    }
}
