//! [`Object`] の欄を、型を決めて読む。欄が無いか型が違えば、その欄の名前で失敗する。

use crate::archive::{Archive, Object, Reference, Value};
use crate::read::Unread;

/// nib の中の一つのオブジェクト。
#[derive(Clone, Copy)]
pub(crate) struct Node<'a> {
    pub(crate) archive: &'a Archive,
    pub(crate) id: Reference,
    pub(crate) object: Object<'a>,
}

fn missing(name: &[u8]) -> Unread {
    Unread::Field(String::from_utf8_lossy(name).into_owned())
}

impl<'a> Node<'a> {
    pub(crate) fn of(archive: &'a Archive, id: Reference) -> Result<Self, Unread> {
        let Some(object) = archive.object(id) else {
            return Err(Unread::Dangling);
        };
        Ok(Self { archive, id, object })
    }

    pub(crate) fn class(&self) -> &'a [u8] {
        self.object.class()
    }

    /// その欄が指すオブジェクト。欄が無いか何も指さなければ `None`。
    pub(crate) fn child(&self, name: &[u8]) -> Result<Option<Self>, Unread> {
        match self.object.field(name) {
            None | Some(Value::Nil) => Ok(None),
            Some(Value::Object(id)) => Self::of(self.archive, *id).map(Some),
            Some(_) => Err(missing(name)),
        }
    }

    pub(crate) fn required(&self, name: &[u8]) -> Result<Self, Unread> {
        match self.child(name)? {
            Some(node) => Ok(node),
            None => Err(missing(name)),
        }
    }

    /// 整数の欄。欄が無ければ `None`。
    pub(crate) fn integer(&self, name: &[u8]) -> Result<Option<i64>, Unread> {
        match self.object.field(name) {
            None => Ok(None),
            Some(Value::Int(value)) => Ok(Some(*value)),
            Some(_) => Err(missing(name)),
        }
    }

    /// 真偽の欄。欄が無ければ `None`。
    pub(crate) fn boolean(&self, name: &[u8]) -> Result<Option<bool>, Unread> {
        match self.object.field(name) {
            None => Ok(None),
            Some(Value::Bool(value)) => Ok(Some(*value)),
            Some(_) => Err(missing(name)),
        }
    }

    /// このオブジェクトが `NSString` のときの文字列。
    pub(crate) fn text(&self) -> Result<String, Unread> {
        let Some(Value::Data(bytes)) = self.object.field(b"NS.bytes") else {
            return Err(missing(b"NS.bytes"));
        };
        match std::str::from_utf8(bytes) {
            Ok(text) => Ok(text.to_owned()),
            Err(_) => Err(missing(b"NS.bytes")),
        }
    }

    /// 欄が指す文字列。欄が無ければ空。
    pub(crate) fn string(&self, name: &[u8]) -> Result<String, Unread> {
        match self.child(name)? {
            Some(node) => node.text(),
            None => Ok(String::new()),
        }
    }

    /// このオブジェクトが並び (`NSArray`・`NSMutableArray`・`NSMutableSet`) のときの要素。
    pub(crate) fn elements(&self) -> Result<Vec<Self>, Unread> {
        let mut elements = Vec::new();
        for (name, value) in self.object.fields() {
            if name != b"UINibEncoderEmptyKey" {
                continue;
            }
            let Value::Object(id) = value else {
                return Err(missing(name));
            };
            elements.push(Self::of(self.archive, *id)?);
        }
        Ok(elements)
    }

    /// 欄が指す並びの要素。欄が無ければ空。
    pub(crate) fn list(&self, name: &[u8]) -> Result<Vec<Self>, Unread> {
        match self.child(name)? {
            Some(node) => node.elements(),
            None => Ok(Vec::new()),
        }
    }
}
