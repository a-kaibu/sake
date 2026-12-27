//! 伝文 (「Message Format」)。種類ごとに要る見出しの欄は [`Kind`] が持つので、欄の足りない伝文は作れない。

use crate::names::{BusName, Interface, Member, ObjectPath};
use crate::signature::{Basic, Type};
use crate::value::{Array, Atom, Value};
use crate::wire::{Reader, Writer};
use crate::{Endian, Invalid};

/// 伝文の全体のバイト数の上限。
const LIMIT: usize = 1 << 27;
/// 版。
const VERSION: u8 = 1;
/// 見出しの、長さの決まった部分。
const FIXED: usize = 16;

/// 返事は要らない。
pub const NO_REPLY_EXPECTED: u8 = 1;
/// 宛先のサービスを起こさない。
pub const NO_AUTO_START: u8 = 2;

/// 伝文の種類と、その種類に要る欄。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// メソッドの呼び出し。
    Call {
        /// 呼ぶ相手のオブジェクト。
        path: ObjectPath,
        /// メソッドのあるインタフェース。
        interface: Option<Interface>,
        /// メソッドの名。
        member: Member,
    },
    /// 呼び出しの返事。
    Return {
        /// 答える呼び出しの番号。
        reply_to: u32,
    },
    /// 呼び出しの失敗。
    Error {
        /// 誤りの名。
        name: Interface,
        /// 答える呼び出しの番号。
        reply_to: u32,
    },
    /// 出来事の知らせ。
    Signal {
        /// 出来事の起きたオブジェクト。
        path: ObjectPath,
        /// シグナルのあるインタフェース。
        interface: Interface,
        /// シグナルの名。
        member: Member,
    },
}

/// 一つの伝文。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// 種類。
    pub kind: Kind,
    /// [`NO_REPLY_EXPECTED`] などの旗。
    pub flags: u8,
    /// 送った側の付ける番号。0 ではない。
    pub serial: u32,
    /// 宛先の接続の名。
    pub destination: Option<BusName>,
    /// 送った接続の名。バスが付ける。
    pub sender: Option<BusName>,
    /// 本体の値。
    pub body: Vec<Value>,
}

/// 見出しの欄の番号と、値の型。
const PATH: u8 = 1;
const INTERFACE: u8 = 2;
const MEMBER: u8 = 3;
const ERROR_NAME: u8 = 4;
const REPLY_SERIAL: u8 = 5;
const DESTINATION: u8 = 6;
const SENDER: u8 = 7;
const SIGNATURE: u8 = 8;
const UNIX_FDS: u8 = 9;
/// 仕様の後から加わった欄。dbus-daemon は値がオブジェクトの道であることを求める。
const CONTAINER_INSTANCE: u8 = 10;

fn field(code: u8, value: Atom) -> Value {
    Value::Struct(vec![Value::Atom(Atom::Byte(code)), Value::Variant(Box::new(Value::Atom(value)))])
}

/// 見出しの欄の配列の要素の型。
fn field_type() -> Type {
    Type::Struct(vec![Type::Basic(Basic::Byte), Type::Variant])
}

impl Message {
    /// 伝文のバイト列。番号が 0 か、大きすぎれば作れない。
    pub fn encode(&self, endian: Endian) -> Result<Vec<u8>, Invalid> {
        if self.serial == 0 {
            return Err(Invalid::Header);
        }
        let types: Vec<Type> = self.body.iter().map(Value::kind).collect();
        let mut body = Writer::new(endian);
        body.values(&self.body)?;

        let text = |text: &str| Atom::String(text.to_owned());
        let mut fields = Vec::new();
        let (number, reply) = match &self.kind {
            Kind::Call { path, interface, member } => {
                fields.push(field(PATH, Atom::ObjectPath(path.clone())));
                fields.extend(interface.as_ref().map(|interface| field(INTERFACE, text(interface.as_str()))));
                fields.push(field(MEMBER, text(member.as_str())));
                (1, None)
            }
            Kind::Return { reply_to } => (2, Some(*reply_to)),
            Kind::Error { name, reply_to } => {
                fields.push(field(ERROR_NAME, text(name.as_str())));
                (3, Some(*reply_to))
            }
            Kind::Signal { path, interface, member } => {
                fields.push(field(PATH, Atom::ObjectPath(path.clone())));
                fields.push(field(INTERFACE, text(interface.as_str())));
                fields.push(field(MEMBER, text(member.as_str())));
                (4, None)
            }
        };
        if let Some(reply) = reply {
            if reply == 0 {
                return Err(Invalid::Header);
            }
            fields.push(field(REPLY_SERIAL, Atom::Uint32(reply)));
        }
        fields.extend(self.destination.as_ref().map(|name| field(DESTINATION, text(name.as_str()))));
        fields.extend(self.sender.as_ref().map(|name| field(SENDER, text(name.as_str()))));
        if !types.is_empty() {
            fields.push(field(SIGNATURE, Atom::Signature(types)));
        }

        let mut out = Writer::new(endian);
        let order = match endian {
            Endian::Little => b'l',
            Endian::Big => b'B',
        };
        out.bytes.extend([order, number, self.flags, VERSION]);
        out.u32(u32::try_from(body.bytes.len()).map_err(|_| Invalid::Length)?);
        out.u32(self.serial);
        out.values(&[Value::Array(Array::new(field_type(), fields)?)])?;
        out.align(8);
        out.bytes.extend(body.bytes);
        if out.bytes.len() > LIMIT { Err(Invalid::Length) } else { Ok(out.bytes) }
    }
}

/// 先頭の伝文のバイト数。見出しの始めの 16 バイトが揃うまでは `None`。
pub fn length(bytes: &[u8]) -> Result<Option<usize>, Invalid> {
    let Some(fixed) = bytes.first_chunk::<FIXED>() else { return Ok(None) };
    let endian = endian(fixed[0])?;
    let mut reader = Reader::new(fixed, 4, endian);
    let body = usize::try_from(reader.u32()?).map_err(|_| Invalid::Length)?;
    reader.u32()?;
    let fields = usize::try_from(reader.u32()?).map_err(|_| Invalid::Length)?;
    let total = FIXED.checked_add(fields).map(|header| header.next_multiple_of(8)).and_then(|header| header.checked_add(body));
    total.filter(|total| *total <= LIMIT).map(Some).ok_or(Invalid::Length)
}

/// 伝文を並べたバイト列の伝文 (知らない種類は飛ばす)。途中で切れていれば誤り。
pub fn decode_all(mut bytes: &[u8]) -> Result<Vec<Message>, Invalid> {
    let mut found = Vec::new();
    while !bytes.is_empty() {
        let length = length(bytes)?.ok_or(Invalid::Length)?;
        let (head, rest) = bytes.split_at_checked(length).ok_or(Invalid::Length)?;
        found.extend(decode(head)?);
        bytes = rest;
    }
    Ok(found)
}

const fn endian(order: u8) -> Result<Endian, Invalid> {
    match order {
        b'l' => Ok(Endian::Little),
        b'B' => Ok(Endian::Big),
        _ => Err(Invalid::Header),
    }
}

/// 読んだ見出しの欄。
#[derive(Default)]
struct Fields {
    path: Option<ObjectPath>,
    interface: Option<Interface>,
    member: Option<Member>,
    error: Option<Interface>,
    reply: Option<u32>,
    destination: Option<BusName>,
    sender: Option<BusName>,
    signature: Vec<Type>,
}

impl Fields {
    fn read(header: &[Value]) -> Result<Fields, Invalid> {
        let mut fields = Fields::default();
        let mut seen = [false; 11];
        for one in header {
            let Value::Struct(parts) = one else { return Err(Invalid::Header) };
            let [Value::Atom(Atom::Byte(code)), Value::Variant(value)] = parts.as_slice() else { return Err(Invalid::Header) };
            if *code == 0 {
                return Err(Invalid::Header);
            }
            // 知らない番号の欄は読み飛ばす。
            let Some(seen) = seen.get_mut(usize::from(*code)) else { continue };
            if core::mem::replace(seen, true) {
                return Err(Invalid::Header);
            }
            let Value::Atom(value) = &**value else { return Err(Invalid::Header) };
            match (*code, value) {
                (PATH, Atom::ObjectPath(path)) => fields.path = Some(path.clone()),
                (INTERFACE, Atom::String(text)) => fields.interface = Some(Interface::new(text)?),
                (MEMBER, Atom::String(text)) => fields.member = Some(Member::new(text)?),
                (ERROR_NAME, Atom::String(text)) => fields.error = Some(Interface::new(text)?),
                (REPLY_SERIAL, Atom::Uint32(serial)) if *serial != 0 => fields.reply = Some(*serial),
                (DESTINATION, Atom::String(text)) => fields.destination = Some(BusName::new(text)?),
                (SENDER, Atom::String(text)) => fields.sender = Some(BusName::new(text)?),
                (SIGNATURE, Atom::Signature(types)) => fields.signature.clone_from(types),
                (UNIX_FDS, Atom::Uint32(_)) | (CONTAINER_INSTANCE, Atom::ObjectPath(_)) => {}
                _ => return Err(Invalid::Header),
            }
        }
        Ok(fields)
    }
}

/// 一つの伝文のバイト列 ([`length`] の長さ) を読む。知らない種類の伝文は `None`。
pub fn decode(bytes: &[u8]) -> Result<Option<Message>, Invalid> {
    if length(bytes)? != Some(bytes.len()) {
        return Err(Invalid::Length);
    }
    let &[order, number, flags, version, ..] = bytes else { return Err(Invalid::Length) };
    let endian = endian(order)?;
    if version != VERSION || number == 0 {
        return Err(Invalid::Header);
    }
    let mut reader = Reader::new(bytes, 4, endian);
    reader.u32()?;
    let serial = reader.u32()?;
    if serial == 0 {
        return Err(Invalid::Header);
    }
    let header = reader.value(&Type::Array(Box::new(field_type())), u8::MAX)?;
    let Value::Array(header) = header else { return Err(Invalid::Header) };
    let fields = Fields::read(header.values())?;
    reader.align(8)?;
    let body = reader.values(&fields.signature)?;
    if reader.at() != bytes.len() {
        return Err(Invalid::Length);
    }
    let Fields { path, interface, member, error, reply, destination, sender, .. } = fields;
    let needed = Invalid::Header;
    let kind = match number {
        1 => Kind::Call { path: path.ok_or(needed)?, interface, member: member.ok_or(needed)? },
        2 => Kind::Return { reply_to: reply.ok_or(needed)? },
        3 => Kind::Error { name: error.ok_or(needed)?, reply_to: reply.ok_or(needed)? },
        4 => Kind::Signal { path: path.ok_or(needed)?, interface: interface.ok_or(needed)?, member: member.ok_or(needed)? },
        _ => return Ok(None),
    };
    Ok(Some(Message { kind, flags, serial, destination, sender, body }))
}
