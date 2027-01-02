//! SDDL の `D:` と `S:` の旗と項目。

use sake_winapi::error::WinError;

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

/// ASCII の大文字にした 2 単位。
fn pair(units: &[u16]) -> Option<[u8; 2]> {
    let [first, second] = units else {
        return None;
    };
    Some([u8::try_from(*first).ok()?.to_ascii_uppercase(), u8::try_from(*second).ok()?.to_ascii_uppercase()])
}

/// 項目の旗の欄。`SA` と `FA` はシステムの一覧の監査の項目だけ。
fn ace_flags(field: &[u16], audit: bool) -> Result<u8, Failure> {
    let bad = Failure::Windows(WinError::INVALID_FLAGS);
    let (pairs, odd) = field.as_chunks::<2>();
    if !odd.is_empty() {
        return Err(Failure::Unmeasured);
    }
    let mut flags = 0;
    for units in pairs {
        let (flag, audit_only) = match pair(units) {
            Some([b'O', b'I']) => (0x01, false),
            Some([b'C', b'I']) => (0x02, false),
            Some([b'N', b'P']) => (0x04, false),
            Some([b'I', b'O']) => (0x08, false),
            Some([b'I', b'D']) => (0x10, false),
            Some([b'S', b'A']) => (0x40, true),
            Some([b'F', b'A']) => (0x80, true),
            _ => return Err(bad),
        };
        if audit_only && !audit {
            return Err(bad);
        }
        flags |= flag;
    }
    Ok(flags)
}

/// 権利の 2 文字の名前の値。
const fn right(name: [u8; 2]) -> Option<u32> {
    Some(match &name {
        b"GA" => 0x1000_0000,
        b"GR" => 0x8000_0000,
        b"GW" => 0x4000_0000,
        b"GX" => 0x2000_0000,
        b"RC" => 0x0002_0000,
        b"SD" => 0x0001_0000,
        b"WD" => 0x0004_0000,
        b"WO" => 0x0008_0000,
        b"RP" => 0x10,
        b"WP" => 0x20,
        b"CC" => 0x1,
        b"DC" => 0x2,
        b"LC" => 0x4,
        b"SW" => 0x8,
        b"LO" => 0x80,
        b"DT" => 0x40,
        b"CR" => 0x100,
        b"FA" => 0x001F_01FF,
        b"FR" => 0x0012_0089,
        b"FW" => 0x0012_0116,
        b"FX" => 0x0012_00A0,
        b"KA" => 0x000F_003F,
        b"KR" | b"KX" => 0x0002_0019,
        b"KW" => 0x0002_0006,
        _ => return None,
    })
}

/// 必須の整合性の項目の権利の値。
const fn mandatory(name: [u8; 2]) -> Option<u32> {
    match &name {
        b"NW" => Some(1),
        b"NR" => Some(2),
        b"NX" => Some(4),
        _ => None,
    }
}

/// 数で書いた権利。0x は 16 進、0 で始まれば 8 進、他は 10 進で、32 ビットを超えれば全ビットに止まる。
fn number(field: &[u16]) -> Result<u32, Failure> {
    let bad = Failure::Windows(WinError::INVALID_ACL);
    let zero = field.first() == Some(&u16::from(b'0'));
    let (radix, digits) = match field.get(1) {
        Some(0x58 | 0x78) if zero => (16, field.get(2..)),
        Some(_) if zero => (8, field.get(1..)),
        _ => (10, Some(field)),
    };
    let digits = digits.ok_or(bad)?;
    if digits.is_empty() {
        return Err(bad);
    }
    let mut value = 0_u32;
    for unit in digits {
        let digit = char::from_u32(u32::from(*unit)).and_then(|unit| unit.to_digit(radix)).ok_or(Failure::Unmeasured)?;
        value = value.saturating_mul(radix).saturating_add(digit);
    }
    Ok(value)
}

/// `unit` が ASCII の数字か。
fn is_digit(unit: u16) -> bool {
    u8::try_from(unit).is_ok_and(|byte| byte.is_ascii_digit())
}

/// 権利の欄。`label` は必須の整合性の項目。
///
/// # 契約
/// - 後: 名前の値と、名前の後に置いた数の和。知らない名前は ERROR_INVALID_ACL @test(recorded_texts_convert_as_windows_does)
fn rights(field: &[u16], label: bool) -> Result<u32, Failure> {
    let bad = Failure::Windows(WinError::INVALID_ACL);
    let mut mask = 0;
    let mut rest = field;
    while let Some(first) = rest.first() {
        if is_digit(*first) {
            return if label { Err(Failure::Unmeasured) } else { Ok(mask | number(rest)?) };
        }
        let Some((units, tail)) = rest.split_at_checked(2) else {
            return Err(Failure::Unmeasured);
        };
        let name = pair(units).ok_or(bad)?;
        mask |= match (label, right(name), mandatory(name)) {
            (true, _, Some(value)) | (false, Some(value), _) => value,
            (false, None, _) | (true, Some(_), None) => return Err(bad),
            (true, None, None) => return Err(Failure::Unmeasured),
        };
        rest = tail;
    }
    Ok(mask)
}

/// `8-4-4-4-12` の形の GUID の 16 バイト。
fn guid(field: &[u16]) -> Option<[u8; 16]> {
    if field.len() != 36 {
        return None;
    }
    let mut digits = Vec::with_capacity(32);
    for (at, unit) in field.iter().enumerate() {
        let unit = char::from_u32(u32::from(*unit))?;
        if matches!(at, 8 | 13 | 18 | 23) {
            if unit != '-' {
                return None;
            }
        } else {
            digits.push(u8::try_from(unit.to_digit(16)?).ok()?);
        }
    }
    let mut bytes = [0; 16];
    for (byte, both) in bytes.iter_mut().zip(digits.as_chunks::<2>().0) {
        let [high, low] = *both;
        *byte = high.checked_mul(16)?.checked_add(low)?;
    }
    // 先頭の 3 つの欄は小さい桁から置く。
    bytes.get_mut(..4)?.reverse();
    bytes.get_mut(4..6)?.reverse();
    bytes.get_mut(6..8)?.reverse();
    Some(bytes)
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
    match (home, kind) {
        (Kind::Access, Kind::Audit) if byte == 0 => return Err(Failure::Windows(WinError::INVALID_DATATYPE)),
        (Kind::Audit, Kind::Access) if byte == 2 => return Err(Failure::Windows(WinError::INVALID_ACL)),
        (home, kind) if home != kind => return Err(Failure::Unmeasured),
        _ => {}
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
