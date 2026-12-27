//! 電文の名前と、データの欄の読み方。

use sake_num::{Absent, OrAbsent as _};

use super::{INVALID_DATA, Item};

/// 読んだ名前。
pub(super) struct Name {
    /// 点で区切ったバイト (根は "."）。最初の 0 の前まで。
    pub(super) text: Vec<u8>,
    /// 名前の次の位置。
    pub(super) end: usize,
    /// 圧縮を解いた、電文の中の長さ。
    pub(super) wire: usize,
}

/// 名前 `message` の `at` から。圧縮の指す先は前後どちらでも辿り、辿る回数は電文の長さより少ない。
pub(super) fn name_at(message: &[u8], mut at: usize) -> Option<Name> {
    let mut text = Vec::new();
    let mut end = None;
    let mut jumps = 0usize;
    let mut wire = 1usize;
    loop {
        let length = *message.get(at)?;
        at = at.checked_add(1)?;
        match length & 0xC0 {
            _ if length == 0 => break,
            0 => {
                let label = message.get(at..at.checked_add(usize::from(length))?)?;
                wire = wire.checked_add(usize::from(length))?.checked_add(1)?;
                if wire > LONGEST_NAME {
                    return None;
                }
                if !text.is_empty() {
                    text.push(b'.');
                }
                text.extend_from_slice(label);
                at = at.checked_add(usize::from(length))?;
            }
            0xC0 => {
                let low = *message.get(at)?;
                end = end.or_else(|| at.checked_add(1));
                jumps = jumps.checked_add(1).filter(|&jumps| jumps < message.len())?;
                at = usize::from(u16::from_be_bytes([length & 0x3F, low]));
            }
            _ => return None,
        }
    }
    if text.is_empty() {
        text.push(b'.');
    }
    if let Some(zero) = text.iter().position(|&byte| byte == 0) {
        text.truncate(zero);
    }
    Some(Name { text, end: end.absent(Absent::Unset, at), wire })
}

/// データの欄を順に読む。どの読み方も、足りなければ ERROR_INVALID_DATA。
pub(super) struct Fields<'a> {
    pub(super) data: &'a [u8],
}

impl<'a> Fields<'a> {
    /// 長さを先に持つ文字列。
    pub(super) fn text(&mut self) -> Result<&'a [u8], u32> {
        let length = self.byte()?;
        self.take(usize::from(length))
    }

    pub(super) fn take(&mut self, length: usize) -> Result<&'a [u8], u32> {
        let (taken, rest) = self.data.split_at_checked(length).ok_or(INVALID_DATA)?;
        self.data = rest;
        Ok(taken)
    }

    pub(super) fn array<const N: usize>(&mut self) -> Result<[u8; N], u32> {
        let (taken, rest) = self.data.split_first_chunk::<N>().ok_or(INVALID_DATA)?;
        self.data = rest;
        Ok(*taken)
    }

    pub(super) fn byte(&mut self) -> Result<u8, u32> {
        self.array::<1>().map(|[byte]| byte)
    }

    /// ネットワークの並びの 16 ビットを、ホストの並びのバイトにする。
    pub(super) fn word(&mut self) -> Result<[u8; 2], u32> {
        self.array::<2>().map(|[high, low]| [low, high])
    }

    pub(super) fn long(&mut self) -> Result<[u8; 4], u32> {
        self.array::<4>().map(|[a, b, c, d]| [d, c, b, a])
    }

    pub(super) const fn rest(&mut self) -> &'a [u8] {
        let rest = self.data;
        self.data = &[];
        rest
    }

    pub(super) const fn done(&self) -> Result<(), u32> {
        if self.data.is_empty() { Ok(()) } else { Err(INVALID_DATA) }
    }

    pub(super) fn nonempty_rest(&mut self) -> Result<&'a [u8], u32> {
        Some(self.rest()).filter(|rest| !rest.is_empty()).ok_or(INVALID_DATA)
    }
}

/// 16 ビットの長さ。収まらなければ ERROR_INVALID_DATA。
pub(super) fn length16(length: usize) -> Result<[u8; 2], u32> {
    u16::try_from(length).map(u16::to_le_bytes).map_err(|_| INVALID_DATA)
}

pub(super) const fn pointer(bytes: Vec<u8>) -> Item {
    Item::Pointer { bytes, counted: true }
}

/// wDataLength に数えない、指す先。
pub(super) fn referred(bytes: &[u8]) -> Item {
    Item::Pointer { bytes: bytes.to_vec(), counted: false }
}

/// 長さ 0 なら NULL、他はバイトを指す。
pub(super) fn blob(bytes: &[u8]) -> Item {
    if bytes.is_empty() { Item::Null } else { referred(bytes) }
}

/// UTF-16 の単位と終わりの 0 のバイト。
pub(super) fn wide_bytes(units: impl Iterator<Item = u16>) -> Vec<u8> {
    units.chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// 名前の、電文の中の長さの上限。
const LONGEST_NAME: usize = 255;
