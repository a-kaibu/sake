//! DIPROPHEADER と、番号ごとの構造体の大きさ。DIPROPPOINTER (APPDATA) は番地の幅で大きさが違う。

use super::{APPDATA, KEYNAME, USERNAME};

/// DIPROPHEADER の後ろの三つの語と dwSize。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// dwSize。
    pub size: u32,
    /// dwHeaderSize。
    pub header_size: u32,
    /// dwObj。
    pub object: u32,
    /// dwHow。
    pub how: u32,
    /// 呼んだプログラムの番地の幅 (DIPROPPOINTER の uData の大きさ)。
    pub pointer: u32,
}

/// プロパティ `id` の構造体の大きさ (合わないと DIERR_INVALIDPARAM)。`None` はどの大きさでも合わない。
pub(super) const fn size_of(id: u32, pointer: u32) -> Option<u32> {
    match id {
        11 | 21 => None,
        APPDATA if pointer == 8 => Some(24),
        4 | 18 | 19 => Some(24),
        12 => Some(552),
        13 | 14 | 16 | KEYNAME | USERNAME | 26 => Some(536),
        _ => Some(20),
    }
}
