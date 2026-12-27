//! 圧縮の形と、作業に要る置き場。

use sake_save::Save;

/// 展開の方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Method {
    /// 圧縮しない。
    #[save(1)]
    Stored,
    /// MSZIP。
    #[save(2)]
    MsZip,
    /// LZX。
    #[save(3)]
    Lzx {
        /// 窓の大きさの指数 (typeCompress の上の 8 ビット)。
        #[save(1)]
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
    #[must_use]
    pub fn room(self, index: usize) -> Room {
        let sizes: &[u32] = match self {
            Self::Stored => &[0x8000, 0x8000],
            Self::MsZip => &[0x800c, 0x8000, 0x10, 0x22b4],
            Self::Lzx { window } => match (index, window) {
                (4, 15..=21) => return Room::Alloc(1_u32.wrapping_shl(u32::from(window)).saturating_add(0x105)),
                (4, _) => return Room::BadWindow,
                (5.., _) => return Room::Ready,
                _ => &[0x9804, 0x8000, 0x2c, 0x2efc],
            },
        };
        match sizes.get(index) {
            Some(&size) => Room::Alloc(size),
            None => Room::Ready,
        }
    }
}
