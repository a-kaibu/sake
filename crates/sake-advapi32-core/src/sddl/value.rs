//! 項目の旗と権利と GUID の欄の値。

use sake_winapi::error::WinError;

use super::Failure;

/// ASCII の大文字にした 2 単位。
fn pair(units: &[u16]) -> Option<[u8; 2]> {
    let [first, second] = units else {
        return None;
    };
    Some([u8::try_from(*first).ok()?.to_ascii_uppercase(), u8::try_from(*second).ok()?.to_ascii_uppercase()])
}

/// 項目の旗の欄。`SA` と `FA` はシステムの一覧の監査の項目だけ。
pub(super) fn ace_flags(field: &[u16], audit: bool) -> Result<u8, Failure> {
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
pub(super) fn rights(field: &[u16], label: bool) -> Result<u32, Failure> {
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
pub(super) fn guid(field: &[u16]) -> Option<[u8; 16]> {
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
