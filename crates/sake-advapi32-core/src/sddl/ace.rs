//! SDDL の `D:` と `S:` の旗と項目。

use sake_winapi::error::WinError;

use super::value::{ace_flags, guid, rights};
use super::{Cursor, Failure, sid};

/// 一覧の大きさの欄に収まる上限。
const MOST_ACL: usize = 0xFFFF;

/// 一覧の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 許可の一覧 (`D:`)。
    Access,
    /// システムの一覧 (`S:`)。
    Audit,
}

/// 読んだ一覧。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Acl {
    /// `P`。
    protected: bool,
    /// `AR`。
    required: bool,
    /// `AI`。
    inherited: bool,
    /// `NO_ACCESS_CONTROL` (一覧の番地が NULL)。
    null: bool,
    /// 対象の型のある項目があるか。
    object: bool,
    count: u16,
    aces: Vec<u8>,
}

impl Acl {
    /// 記述子の制御の旗。`system` はシステムの一覧。
    ///
    /// # 契約
    /// - 後: 一覧があることと `P`・`AR`・`AI` の旗 @test(recorded_texts_convert_as_windows_does)
    #[must_use]
    pub fn control(&self, system: bool) -> u16 {
        let (present, protected, required, inherited) = if system { (0x10, 0x2000, 0x200, 0x800) } else { (0x4, 0x1000, 0x100, 0x400) };
        let mut control = present;
        for (set, flag) in [(self.protected, protected), (self.required, required), (self.inherited, inherited)] {
            if set {
                control |= flag;
            }
        }
        control
    }

    /// 一覧のバイト。`NO_ACCESS_CONTROL` は `None`。
    ///
    /// # 契約
    /// - 拒む: 65535 バイトを超える一覧は測っていない
    /// - 後: 版、大きさ、数と項目 @test(recorded_texts_convert_as_windows_does)
    ///
    /// # Errors
    /// 大き過ぎる一覧。
    pub fn bytes(&self) -> Result<Option<Vec<u8>>, Failure> {
        if self.null {
            return Ok(None);
        }
        let size = self.aces.len().saturating_add(8);
        let size = u16::try_from(size.min(MOST_ACL.saturating_add(1))).map_err(|_| Failure::Unmeasured)?;
        let mut bytes = vec![if self.object { 4 } else { 2 }, 0];
        bytes.extend_from_slice(&size.to_le_bytes());
        bytes.extend_from_slice(&self.count.to_le_bytes());
        bytes.extend_from_slice(&[0, 0]);
        bytes.extend_from_slice(&self.aces);
        Ok(Some(bytes))
    }
}

/// 項目の種類の欄の、種類のバイトと、置ける一覧。
fn ace_type(field: &[u16]) -> Result<(u8, Kind), Failure> {
    let mut name = String::with_capacity(field.len());
    for unit in field {
        name.push(char::from_u32(u32::from(*unit)).ok_or(Failure::Unmeasured)?.to_ascii_uppercase());
    }
    match name.as_str() {
        "A" => Ok((0x00, Kind::Access)),
        "D" => Ok((0x01, Kind::Access)),
        "OA" => Ok((0x05, Kind::Access)),
        "AU" => Ok((0x02, Kind::Audit)),
        "ML" => Ok((0x11, Kind::Audit)),
        "" | "Q" => Err(Failure::Windows(WinError::INVALID_DATATYPE)),
        _ => Err(Failure::Unmeasured),
    }
}

/// `OA` の項目の、SID の前に置くバイト。対象の型と受け継ぐ型の一方だけがある形を測った (どちらも無ければ一覧の大きさが項目の和と
/// 合わないので、測っていない形にする)。
fn object_ace(object: &[u16], inherited: &[u16]) -> Result<Vec<u8>, Failure> {
    let (flags, field): (u32, &[u16]) = match (object.is_empty(), inherited.is_empty()) {
        (false, true) => (1, object),
        (true, false) => (2, inherited),
        (true, true) | (false, false) => return Err(Failure::Unmeasured),
    };
    let mut bytes = flags.to_le_bytes().to_vec();
    bytes.extend_from_slice(&guid(field).ok_or(Failure::Unmeasured)?);
    Ok(bytes)
}

/// 一つの項目の欄を読んで `acl` に足す。
fn ace(body: &[u16], kind: Kind, acl: &mut Acl) -> Result<(), Failure> {
    let mut fields = Vec::new();
    for field in body.split(|unit| *unit == u16::from(b';')) {
        fields.push(field);
    }
    let [kind_field, flag_field, right_field, object_field, inherit_field, sid_field] = fields.as_slice() else {
        return Err(Failure::Windows(WinError::INVALID_PARAMETER));
    };
    if kind_field.first() == Some(&u16::from(b' ')) {
        return Err(Failure::Windows(WinError::INVALID_ACL));
    }
    let (byte, home) = ace_type(kind_field)?;
    if home != kind {
        // 違う一覧に置いた `A` と `AU` の番号だけを測った。
        return Err(match byte {
            0x00 => Failure::Windows(WinError::INVALID_DATATYPE),
            0x02 => Failure::Windows(WinError::INVALID_ACL),
            _ => Failure::Unmeasured,
        });
    }
    let flags = ace_flags(flag_field, byte == 2)?;
    let mask = rights(right_field, byte == 0x11)?;
    let object = if byte == 5 {
        acl.object = true;
        object_ace(object_field, inherit_field)?
    } else if object_field.is_empty() && inherit_field.is_empty() {
        Vec::new()
    } else {
        return Err(Failure::Windows(WinError::INVALID_ACL));
    };
    let sid = sid(sid_field)?;
    let size = u16::try_from(sid.len().saturating_add(object.len()).saturating_add(8)).map_err(|_| Failure::Unmeasured)?;
    acl.aces.extend_from_slice(&[byte, flags]);
    acl.aces.extend_from_slice(&size.to_le_bytes());
    acl.aces.extend_from_slice(&mask.to_le_bytes());
    acl.aces.extend_from_slice(&object);
    acl.aces.extend_from_slice(&sid);
    acl.count = acl.count.checked_add(1).ok_or(Failure::Unmeasured)?;
    Ok(())
}

/// `D:` か `S:` の後の旗と項目の並びを読む。
///
/// # Errors
/// [`Failure`]。
pub(crate) fn acl(cursor: &mut Cursor<'_>, kind: Kind) -> Result<Acl, Failure> {
    let mut acl = Acl::default();
    loop {
        if cursor.eat("P") {
            acl.protected = true;
        } else if cursor.eat("AI") {
            acl.inherited = true;
        } else if cursor.eat("AR") {
            acl.required = true;
        } else if cursor.eat("NO_ACCESS_CONTROL") {
            acl.null = true;
            break;
        } else {
            break;
        }
    }
    // `NO_ACCESS_CONTROL` の後には次の組しか置けない。
    if acl.null && cursor.peek().is_some() && !cursor.at_tag() {
        return Err(Failure::Windows(WinError::INVALID_PARAMETER));
    }
    cursor.skip_spaces();
    while cursor.eat("(") {
        let Some(len) = cursor.rest.iter().position(|unit| *unit == u16::from(b')')) else {
            return Err(Failure::Windows(WinError::INVALID_ACL));
        };
        let body = cursor.advance(len);
        cursor.advance(1);
        ace(body, kind, &mut acl)?;
        cursor.skip_spaces();
    }
    if cursor.peek().is_some() && !cursor.at_tag() {
        return Err(Failure::Unmeasured);
    }
    Ok(acl)
}
