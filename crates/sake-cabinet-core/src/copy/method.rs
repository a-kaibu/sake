//! 圧縮の形と、作業に要る置き場。

use sake_save::Save;
use sake_winapi::word::Word;

/// 展開の方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Method {
    /// 圧縮しない。
    Stored,
    /// MSZIP。
    MsZip,
    /// LZX。
    Lzx {
        /// 窓の大きさの指数 (typeCompress の上の 8 ビット)。
        window: u8,
    },
}

/// 作業の置き場の一つ分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// この大きさを得る。
    Alloc(u32),
    /// 揃った。
    Ready,
    /// 窓の大きさが扱える範囲の外なので、得た分を返して失敗する。
    BadWindow,
}

impl Method {
    /// `index` 番目の作業の置き場。初めの二つが入力と出力。大きさは Windows の cabinet.dll が求めるもの (guest/fdilzx.golden の alloc)。
    /// MSZIP と LZX の展開の状態は番地を持つので x64 で大きい (guest/x64fdipartial.golden・guest/x64fdilzx.golden)。
    #[must_use]
    pub fn room(self, index: usize, word: Word) -> Room {
        let sizes: &[u32] = match self {
            Self::Stored => &[0x8000, 0x8000],
            Self::MsZip => match word {
                Word::Narrow => &[0x800c, 0x8000, 0x10, 0x22b4],
                Word::Wide => &[0x800c, 0x8000, 0x20, 0x4538],
            },
            Self::Lzx { window } => match (index, window) {
                (4, 15..=21) => return Room::Alloc(1_u32.wrapping_shl(u32::from(window)).saturating_add(0x105)),
                (4, _) => return Room::BadWindow,
                (5.., _) => return Room::Ready,
                _ => match word {
                    Word::Narrow => &[0x9804, 0x8000, 0x2c, 0x2efc],
                    Word::Wide => &[0x9804, 0x8000, 0x50, 0x2f28],
                },
            },
        };
        match sizes.get(index) {
            Some(&size) => Room::Alloc(size),
            None => Room::Ready,
        }
    }
}
