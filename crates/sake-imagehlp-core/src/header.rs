//! 証明書の関数と署名の対象の関数が、同じく受ける見出し。

use sake_winapi::word::Word;
use sake_pe::u32_at;

use crate::checksum::NEW_HEADER;

/// 見出しの版の欄の、`PE` の見出しからの位置。
const MAGIC: usize = 24;

/// 受けた見出し。
#[derive(Debug, Clone, Copy)]
pub(crate) struct Accepted {
    /// `PE` の見出しの位置。
    pub(crate) lfanew: u32,
    /// `PE` の見出しの、ホストの中の位置。
    pub(crate) header: usize,
    /// オプションの見出しの位置。
    pub(crate) optional: usize,
    /// 番地の幅 (PE32 か PE32+)。
    pub(crate) pointers: Word,
}

/// `MZ` と `PE\0\0`、版が 32 ビットか 64 ビット、リンカの版が 3 以上か小版が 5 以上の像の見出し。他は `None`。
pub(crate) fn accepted(file: &[u8]) -> Option<Accepted> {
    if !file.starts_with(b"MZ") {
        return None;
    }
    let lfanew = u32_at(file, NEW_HEADER)?;
    let header = usize::try_from(lfanew).ok()?;
    if u32_at(file, header)? != 0x4550 {
        return None;
    }
    let optional = header.checked_add(MAGIC)?;
    let pointers = match u16::from_le_bytes([*file.get(optional)?, *file.get(optional.checked_add(1)?)?]) {
        0x10B => Word::Narrow,
        0x20B => Word::Wide,
        _ => return None,
    };
    let major = *file.get(optional.checked_add(2)?)?;
    let minor = *file.get(optional.checked_add(3)?)?;
    (major >= 3 || minor >= 5).then_some(Accepted { lfanew, header, optional, pointers })
}
