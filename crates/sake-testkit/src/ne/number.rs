//! 表の大きさの数え方。

pub(super) fn number(value: usize) -> Option<u16> {
    u16::try_from(value).ok()
}

/// `len` バイトが占める区画の数。
pub(super) const fn sectors(len: usize) -> usize {
    len.div_ceil(16)
}

/// 区画の終わりまで 0 で埋める。
pub(super) fn padded(mut bytes: Vec<u8>) -> Vec<u8> {
    bytes.resize(bytes.len().next_multiple_of(16), 0);
    bytes
}

/// 長さの付いた名前 `text` を `names` に足し、位置を返す。
pub(super) fn counted(names: &mut Vec<u8>, text: &str) -> Option<u16> {
    let at = number(names.len())?;
    names.push(u8::try_from(text.len()).ok()?);
    names.extend_from_slice(text.as_bytes());
    Some(at)
}
