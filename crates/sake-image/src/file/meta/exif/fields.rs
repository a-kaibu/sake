//! IFD の項目の値。

use sake_num::{Absent, OrAbsent as _};

use super::{Scalar, Tiff, Unknown, Value};

/// 中身を別の読み手が読むか、特別な形にする番号。読み方を測っていない。
const NESTED: [u16; 9] = [0x02bc, 0x83bb, 0x8649, 0x8773, 0xa005, 0x9c9b, 0x9c9c, 0x9c9d, 0x9c9e];
/// XPSubject。上の番号の並びの続き。
const SUBJECT: u16 = 0x9c9f;
/// 利用者の注釈。
const COMMENT: u16 = 0x9286;
/// 注釈の文字の種類の名乗り。
const ASCII: &[u8] = b"ASCII\0\0\0";

/// 位置 `entry` の番号 `tag` の項目の値。
pub(super) fn value(tiff: Tiff<'_>, entry: usize, tag: u16) -> Result<Value, Unknown> {
    if NESTED.contains(&tag) || tag == SUBJECT {
        return Err(Unknown);
    }
    let kind = tiff.short(entry.saturating_add(2))?;
    let count = usize::try_from(tiff.long(entry.saturating_add(4))?).map_err(|_| Unknown)?;
    let width: usize = match kind {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 => 4,
        5 | 10 | 12 => 8,
        _ => return Err(Unknown),
    };
    let len = count.checked_mul(width).filter(|_| count != 0).ok_or(Unknown)?;
    let field = entry.saturating_add(8);
    let at = if len <= 4 { field } else { usize::try_from(tiff.long(field)?).map_err(|_| Unknown)? };
    let raw = tiff.bytes(at, len)?;
    if tag == COMMENT {
        return comment(raw);
    }
    match kind {
        2 => text(raw),
        7 => Ok(Value::Blob(raw.to_vec())),
        _ => numbers(tiff, kind, raw, count),
    }
}

/// ASCII の注釈は UTF-16 の文字列になる。ほかの種類の注釈は測っていない。
fn comment(raw: &[u8]) -> Result<Value, Unknown> {
    let said = raw.strip_prefix(ASCII).ok_or(Unknown)?;
    if !said.iter().all(|byte| (0x20..0x7f).contains(byte)) {
        return Err(Unknown);
    }
    Ok(Value::Wide(said.iter().map(|&byte| u16::from(byte)).collect()))
}

/// 0 で区切った文字列。一つなら文字列、二つ以上なら文字列の並び。
fn text(raw: &[u8]) -> Result<Value, Unknown> {
    let body = raw.strip_suffix(&[0]).absent(Absent::Omitted, raw);
    let parts: Vec<&[u8]> = body.split(|&byte| byte == 0).collect();
    match parts.as_slice() {
        &[one] => Ok(Value::Text(one.to_vec())),
        parts if parts.iter().all(|part| !part.is_empty()) => Ok(Value::Texts(parts.iter().map(|part| part.to_vec()).collect())),
        _ => Err(Unknown),
    }
}

/// 型 `kind` の数。`raw` は項目の値のバイト列で、並びは小さい桁からに直す。
fn numbers(tiff: Tiff<'_>, kind: u16, raw: &[u8], count: usize) -> Result<Value, Unknown> {
    let (scalar, unit) = match kind {
        1 => (Scalar::Unsigned8, 1),
        3 => (Scalar::Unsigned16, 2),
        4 => (Scalar::Unsigned32, 4),
        5 => (Scalar::Rational, 4),
        6 => (Scalar::Signed8, 1),
        8 => (Scalar::Signed16, 2),
        9 => (Scalar::Signed32, 4),
        10 => (Scalar::SignedRational, 4),
        11 => (Scalar::Float, 4),
        12 => (Scalar::Double, 8),
        _ => return Err(Unknown),
    };
    let mut bytes = Vec::with_capacity(raw.len());
    for part in raw.chunks(unit) {
        let mut part = part.to_vec();
        if !tiff.little {
            part.reverse();
        }
        bytes.append(&mut part);
    }
    if count > 1 {
        // 符号の付く 8 と 16 ビットの並びは測っていない。
        if matches!(scalar, Scalar::Signed8 | Scalar::Signed16) {
            return Err(Unknown);
        }
        return Ok(Value::Numbers(scalar, bytes));
    }
    let mut number = [0; 8];
    for (to, &from) in number.iter_mut().zip(&bytes) {
        *to = from;
    }
    Ok(Value::Number(scalar, u64::from_le_bytes(number)))
}
