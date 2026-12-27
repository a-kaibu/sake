//! 値のバイトの並び (「Marshaling」)。位置の境界は伝文の先頭から数え、詰め物は 0。

use crate::names::ObjectPath;
use crate::signature::{self, Basic, Type};
use crate::value::{Array, Atom, Value};

/// 配列のバイト数の上限。
const ARRAY: usize = 1 << 26;
/// 値の入れ子の上限 (Variant の中も数える)。
const NESTING: u8 = 64;

/// バイトの並びがおかしい。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid {
    /// 署名の形でない。
    Signature,
    /// 入れ子が深すぎる。
    Depth,
    /// 名前の形でない。
    Name,
    /// 配列の要素の型が違う。
    Mismatch,
    /// 中身が足りないか余る。
    Length,
    /// 詰め物が 0 でない。
    Padding,
    /// UTF-8 でないか、0 を含む文字列。
    Text,
    /// 0 と 1 でない真偽値。
    Boolean,
    /// 見出しの欄がおかしい。
    Header,
}

/// 伝文の数のバイトの順。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endian {
    /// 下位が先。
    Little,
    /// 上位が先。
    Big,
}

pub(crate) struct Writer {
    pub(crate) bytes: Vec<u8>,
    endian: Endian,
}

impl Writer {
    pub(crate) const fn new(endian: Endian) -> Writer {
        Writer { bytes: Vec::new(), endian }
    }

    pub(crate) fn align(&mut self, to: usize) {
        let length = self.bytes.len().next_multiple_of(to);
        self.bytes.resize(length, 0);
    }

    /// 下位が先の `little` を、境界を合わせて伝文の順で置く。
    fn number<const N: usize>(&mut self, mut little: [u8; N]) {
        self.align(N);
        if self.endian == Endian::Big {
            little.reverse();
        }
        self.bytes.extend_from_slice(&little);
    }

    pub(crate) fn u32(&mut self, value: u32) {
        self.number(value.to_le_bytes());
    }

    fn string(&mut self, text: &str) -> Result<(), Invalid> {
        self.u32(u32::try_from(text.len()).map_err(|_| Invalid::Length)?);
        self.bytes.extend_from_slice(text.as_bytes());
        self.bytes.push(0);
        Ok(())
    }

    pub(crate) fn signature(&mut self, types: &[Type]) -> Result<(), Invalid> {
        let text = signature::text(types);
        // 型の列として読み直せるものだけを書く。
        signature::parse(&text)?;
        self.bytes.push(u8::try_from(text.len()).map_err(|_| Invalid::Signature)?);
        self.bytes.extend(text);
        self.bytes.push(0);
        Ok(())
    }

    fn atom(&mut self, atom: &Atom) -> Result<(), Invalid> {
        match atom {
            Atom::Byte(value) => self.bytes.push(*value),
            Atom::Boolean(value) => self.u32(u32::from(*value)),
            Atom::Int16(value) => self.number(value.to_le_bytes()),
            Atom::Uint16(value) => self.number(value.to_le_bytes()),
            Atom::Int32(value) => self.number(value.to_le_bytes()),
            Atom::Uint32(value) | Atom::UnixFd(value) => self.u32(*value),
            Atom::Int64(value) => self.number(value.to_le_bytes()),
            Atom::Uint64(value) | Atom::Double(value) => self.number(value.to_le_bytes()),
            Atom::String(text) => {
                if text.contains('\0') {
                    return Err(Invalid::Text);
                }
                self.string(text)?;
            }
            Atom::ObjectPath(path) => self.string(path.as_str())?,
            Atom::Signature(types) => self.signature(types)?,
        }
        Ok(())
    }

    pub(crate) fn value(&mut self, value: &Value, room: u8) -> Result<(), Invalid> {
        let room = room.checked_sub(1).ok_or(Invalid::Depth)?;
        match value {
            Value::Atom(atom) => self.atom(atom)?,
            Value::Array(array) => {
                self.align(4);
                let at = self.bytes.len();
                self.u32(0);
                // 長さは、最初の要素の境界から後ろだけを数える。
                self.align(array.element().alignment());
                let start = self.bytes.len();
                for value in array.values() {
                    self.value(value, room)?;
                }
                let length = self.bytes.len().saturating_sub(start);
                if length > ARRAY {
                    return Err(Invalid::Length);
                }
                let mut little = u32::try_from(length).map_err(|_| Invalid::Length)?.to_le_bytes();
                if self.endian == Endian::Big {
                    little.reverse();
                }
                if let Some(field) = self.bytes.get_mut(at..).and_then(<[u8]>::first_chunk_mut::<4>) {
                    *field = little;
                }
            }
            Value::Struct(fields) => {
                self.align(8);
                for field in fields {
                    self.value(field, room)?;
                }
            }
            Value::Entry(key, value) => {
                self.align(8);
                self.atom(key)?;
                self.value(value, room)?;
            }
            Value::Variant(inner) => {
                self.signature(&[inner.kind()])?;
                self.value(inner, room)?;
            }
        }
        Ok(())
    }

    /// 本体や見出しの値を並べる。
    pub(crate) fn values(&mut self, values: &[Value]) -> Result<(), Invalid> {
        values.iter().try_for_each(|value| self.value(value, NESTING))
    }
}

pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    /// 伝文の先頭からの位置。
    at: usize,
    endian: Endian,
}

impl<'a> Reader<'a> {
    pub(crate) const fn new(bytes: &'a [u8], at: usize, endian: Endian) -> Reader<'a> {
        Reader { bytes, at, endian }
    }

    pub(crate) const fn at(&self) -> usize {
        self.at
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], Invalid> {
        let end = self.at.checked_add(count).ok_or(Invalid::Length)?;
        let taken = self.bytes.get(self.at..end).ok_or(Invalid::Length)?;
        self.at = end;
        Ok(taken)
    }

    pub(crate) fn align(&mut self, to: usize) -> Result<(), Invalid> {
        let padding = self.take(self.at.next_multiple_of(to).saturating_sub(self.at))?;
        if padding.iter().all(|byte| *byte == 0) { Ok(()) } else { Err(Invalid::Padding) }
    }

    /// 境界を合わせて読み、下位が先の並びにする。
    fn number<const N: usize>(&mut self) -> Result<[u8; N], Invalid> {
        self.align(N)?;
        let mut bytes: [u8; N] = self.take(N)?.try_into().map_err(|_| Invalid::Length)?;
        if self.endian == Endian::Big {
            bytes.reverse();
        }
        Ok(bytes)
    }

    pub(crate) fn u8(&mut self) -> Result<u8, Invalid> {
        let [byte] = self.number::<1>()?;
        Ok(byte)
    }

    pub(crate) fn u32(&mut self) -> Result<u32, Invalid> {
        Ok(u32::from_le_bytes(self.number()?))
    }

    fn length(&mut self) -> Result<usize, Invalid> {
        usize::try_from(self.u32()?).map_err(|_| Invalid::Length)
    }

    /// 後ろに 0 の付く `length` バイトの文字列。
    fn text(&mut self, length: usize) -> Result<&'a str, Invalid> {
        let text = self.take(length)?;
        if self.take(1)? != [0] || text.contains(&0) {
            return Err(Invalid::Text);
        }
        core::str::from_utf8(text).map_err(|_| Invalid::Text)
    }

    fn string(&mut self) -> Result<&'a str, Invalid> {
        let length = self.length()?;
        self.text(length)
    }

    pub(crate) fn signature(&mut self) -> Result<Vec<Type>, Invalid> {
        let length = usize::from(self.u8()?);
        signature::parse(self.text(length)?.as_bytes())
    }

    fn atom(&mut self, kind: Basic) -> Result<Atom, Invalid> {
        Ok(match kind {
            Basic::Byte => Atom::Byte(self.u8()?),
            Basic::Boolean => match self.u32()? {
                0 => Atom::Boolean(false),
                1 => Atom::Boolean(true),
                _ => return Err(Invalid::Boolean),
            },
            Basic::Int16 => Atom::Int16(i16::from_le_bytes(self.number()?)),
            Basic::Uint16 => Atom::Uint16(u16::from_le_bytes(self.number()?)),
            Basic::Int32 => Atom::Int32(i32::from_le_bytes(self.number()?)),
            Basic::Uint32 => Atom::Uint32(self.u32()?),
            Basic::Int64 => Atom::Int64(i64::from_le_bytes(self.number()?)),
            Basic::Uint64 => Atom::Uint64(u64::from_le_bytes(self.number()?)),
            Basic::Double => Atom::Double(u64::from_le_bytes(self.number()?)),
            Basic::String => Atom::String(self.string()?.to_owned()),
            Basic::ObjectPath => Atom::ObjectPath(ObjectPath::new(self.string()?)?),
            Basic::Signature => Atom::Signature(self.signature()?),
            Basic::UnixFd => Atom::UnixFd(self.u32()?),
        })
    }

    pub(crate) fn value(&mut self, kind: &Type, room: u8) -> Result<Value, Invalid> {
        let room = room.checked_sub(1).ok_or(Invalid::Depth)?;
        Ok(match kind {
            Type::Basic(basic) => Value::Atom(self.atom(*basic)?),
            Type::Array(element) => {
                let length = self.length()?;
                if length > ARRAY {
                    return Err(Invalid::Length);
                }
                self.align(element.alignment())?;
                let end = self.at.checked_add(length).ok_or(Invalid::Length)?;
                let mut values = Vec::new();
                while self.at < end {
                    values.push(self.value(element, room)?);
                }
                if self.at != end {
                    return Err(Invalid::Length);
                }
                Value::Array(Array::new((**element).clone(), values)?)
            }
            Type::Struct(fields) => {
                self.align(8)?;
                Value::Struct(fields.iter().map(|field| self.value(field, room)).collect::<Result<_, _>>()?)
            }
            Type::Entry(key, value) => {
                self.align(8)?;
                let key = self.atom(*key)?;
                Value::Entry(key, Box::new(self.value(value, room)?))
            }
            Type::Variant => {
                let types = self.signature()?;
                let [inner] = types.as_slice() else { return Err(Invalid::Signature) };
                Value::Variant(Box::new(self.value(inner, room)?))
            }
        })
    }

    pub(crate) fn values(&mut self, types: &[Type]) -> Result<Vec<Value>, Invalid> {
        types.iter().map(|kind| self.value(kind, NESTING)).collect()
    }
}
