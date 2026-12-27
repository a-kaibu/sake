//! 型の署名 (「Type System」)。長さは 255 まで、配列と構造体の入れ子はそれぞれ 32 まで。

use crate::Invalid;

/// 入れ子の深さの上限 (配列と構造体のそれぞれ)。
const DEPTH: u8 = 32;
/// 署名の長さの上限。
pub const LENGTH: usize = 255;

/// 中に型を持たない型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Basic {
    /// `y`
    Byte,
    /// `b`
    Boolean,
    /// `n`
    Int16,
    /// `q`
    Uint16,
    /// `i`
    Int32,
    /// `u`
    Uint32,
    /// `x`
    Int64,
    /// `t`
    Uint64,
    /// `d`
    Double,
    /// `s`
    String,
    /// `o`
    ObjectPath,
    /// `g`
    Signature,
    /// `h`
    UnixFd,
}

impl Basic {
    const fn code(self) -> u8 {
        match self {
            Basic::Byte => b'y',
            Basic::Boolean => b'b',
            Basic::Int16 => b'n',
            Basic::Uint16 => b'q',
            Basic::Int32 => b'i',
            Basic::Uint32 => b'u',
            Basic::Int64 => b'x',
            Basic::Uint64 => b't',
            Basic::Double => b'd',
            Basic::String => b's',
            Basic::ObjectPath => b'o',
            Basic::Signature => b'g',
            Basic::UnixFd => b'h',
        }
    }

    const fn from_code(code: u8) -> Option<Basic> {
        Some(match code {
            b'y' => Basic::Byte,
            b'b' => Basic::Boolean,
            b'n' => Basic::Int16,
            b'q' => Basic::Uint16,
            b'i' => Basic::Int32,
            b'u' => Basic::Uint32,
            b'x' => Basic::Int64,
            b't' => Basic::Uint64,
            b'd' => Basic::Double,
            b's' => Basic::String,
            b'o' => Basic::ObjectPath,
            b'g' => Basic::Signature,
            b'h' => Basic::UnixFd,
            _ => return None,
        })
    }
}

/// 一つの完全な型。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Type {
    /// 中に型を持たない型。
    Basic(Basic),
    /// 型を値と一緒に持つ。
    Variant,
    /// 同じ型の並び。
    Array(Box<Type>),
    /// 欄は一つ以上。
    Struct(Vec<Type>),
    /// 配列の要素にだけ現れる、鍵と値の組。
    Entry(Basic, Box<Type>),
}

impl Type {
    /// 値を置く位置の境界。
    pub(crate) const fn alignment(&self) -> usize {
        match self {
            Type::Variant | Type::Basic(Basic::Byte | Basic::Signature) => 1,
            Type::Basic(Basic::Int16 | Basic::Uint16) => 2,
            Type::Basic(Basic::Boolean | Basic::Int32 | Basic::Uint32 | Basic::String | Basic::ObjectPath | Basic::UnixFd) | Type::Array(_) => 4,
            Type::Basic(Basic::Int64 | Basic::Uint64 | Basic::Double) | Type::Struct(_) | Type::Entry(..) => 8,
        }
    }

    /// 署名の字句を `out` に足す。
    pub(crate) fn write(&self, out: &mut Vec<u8>) {
        match self {
            Type::Basic(basic) => out.push(basic.code()),
            Type::Variant => out.push(b'v'),
            Type::Array(element) => {
                out.push(b'a');
                element.write(out);
            }
            Type::Struct(fields) => {
                out.push(b'(');
                for field in fields {
                    field.write(out);
                }
                out.push(b')');
            }
            Type::Entry(key, value) => {
                out.push(b'{');
                out.push(key.code());
                value.write(out);
                out.push(b'}');
            }
        }
    }
}

/// 署名の、配列と構造体の残りの深さ。
#[derive(Clone, Copy)]
struct Room {
    arrays: u8,
    structs: u8,
}

fn one(rest: &mut &[u8], room: Room, element: bool) -> Result<Type, Invalid> {
    let (&code, tail) = rest.split_first().ok_or(Invalid::Signature)?;
    *rest = tail;
    if let Some(basic) = Basic::from_code(code) {
        return Ok(Type::Basic(basic));
    }
    match code {
        b'v' => Ok(Type::Variant),
        b'a' => {
            let arrays = room.arrays.checked_sub(1).ok_or(Invalid::Depth)?;
            Ok(Type::Array(Box::new(one(rest, Room { arrays, ..room }, true)?)))
        }
        b'(' => {
            let structs = room.structs.checked_sub(1).ok_or(Invalid::Depth)?;
            let mut fields = Vec::new();
            while rest.first() != Some(&b')') {
                fields.push(one(rest, Room { structs, ..room }, false)?);
            }
            *rest = rest.get(1..).ok_or(Invalid::Signature)?;
            if fields.is_empty() { Err(Invalid::Signature) } else { Ok(Type::Struct(fields)) }
        }
        b'{' if element => {
            let structs = room.structs.checked_sub(1).ok_or(Invalid::Depth)?;
            let Type::Basic(key) = one(rest, room, false)? else { return Err(Invalid::Signature) };
            let value = one(rest, Room { structs, ..room }, false)?;
            let (&close, tail) = rest.split_first().ok_or(Invalid::Signature)?;
            *rest = tail;
            if close == b'}' { Ok(Type::Entry(key, Box::new(value))) } else { Err(Invalid::Signature) }
        }
        _ => Err(Invalid::Signature),
    }
}

/// 署名の字句の列を、型の列にする。
pub fn parse(text: &[u8]) -> Result<Vec<Type>, Invalid> {
    if text.len() > LENGTH {
        return Err(Invalid::Signature);
    }
    let mut rest = text;
    let mut types = Vec::new();
    while !rest.is_empty() {
        types.push(one(&mut rest, Room { arrays: DEPTH, structs: DEPTH }, false)?);
    }
    Ok(types)
}

/// 型の列の署名。
#[must_use]
pub fn text(types: &[Type]) -> Vec<u8> {
    let mut out = Vec::new();
    for one in types {
        one.write(&mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{parse, text};

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(4000))]

        /// 読めた署名は、書き直すと同じ字句になる。
        #[test]
        fn a_parsed_signature_is_written_back(bytes in "[ybnqiuxtdsoghva(){}]{0,24}") {
            if let Ok(types) = parse(bytes.as_bytes()) {
                prop_assert_eq!(text(&types), bytes.as_bytes());
            }
        }
    }
}
