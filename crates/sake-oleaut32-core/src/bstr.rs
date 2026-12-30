//! BSTR の長さの分け方と、元の文字列を読む区切り (guest/bstr.golden)。

pub mod calls;
pub mod shared;

/// ヒープに入らないと測った最も短い長さ (guest/bstr.golden の alloc.3fffffff)。
const TOO_LONG: u32 = 0x3FFF_FFFF;
/// ヒープに入らないと測った最も長い長さ (guest/bstr.golden の alloc.7ffffff0)。
const TOO_LONG_LAST: u32 = 0x7FFF_FFF0;
/// 長さとして断られる最も短い長さ。
const REFUSED: u32 = 0x8000_0000;
/// 元の文字列を一度に読むバイトの数の上限。
const CHUNK: u32 = 0x1_0000;

/// 長さ `length` (UTF-16 の単位) の BSTR の置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// 中身が `bytes` バイトで置ける。
    Fits {
        /// 中身のバイトの数 (前の語に書く値)。
        bytes: u32,
    },
    /// 長さとして断られる。
    Refused,
    /// ヒープに入らない。
    TooLong,
    /// Windows で測っていない。
    Unmeasured,
}

/// 長さ `length` の BSTR の置き場所。
///
/// # 契約
/// - 後: 0x80000000 以上は `Refused`、0x3FFFFFFF から 0x7FFFFFF0 は `TooLong`、その間の残りは `Unmeasured`。他は中身が長さの 2 倍 @kani(oleaut_bstr_room) @test(the_length_is_twice_the_units)
#[must_use]
pub const fn room(length: u32) -> Room {
    match length {
        REFUSED.. => Room::Refused,
        TOO_LONG..=TOO_LONG_LAST => Room::TooLong,
        0..TOO_LONG => Room::Fits { bytes: length.saturating_mul(2) },
        _ => Room::Unmeasured,
    }
}

/// 中身が `bytes` バイトの BSTR の UTF-16 の単位の数 (奇数のバイトは切り捨て)。
#[must_use]
pub const fn units(bytes: u32) -> u32 {
    bytes >> 1
}

/// 元の文字列の、まだ読んでいない所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unread {
    /// 次に読む番地。
    pub at: u32,
    /// 残りのバイトの数。
    pub bytes: u32,
}

impl Unread {
    /// 次に読む区切りと、その後の残り。残りが無ければ `None`。
    ///
    /// # 契約
    /// - 後: 区切りは残りの先頭の 0x10000 バイト以下で、区切りと残りを合わせると元になる @test(the_pieces_cover_the_source)
    #[must_use]
    pub fn split(self) -> Option<(Unread, Unread)> {
        let count = self.bytes.min(CHUNK);
        (count != 0).then(|| (Unread { at: self.at, bytes: count }, Unread { at: self.at.wrapping_add(count), bytes: self.bytes.saturating_sub(count) }))
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Room, Unread, room, units};

    proptest! {
        #[test]
        fn the_length_is_twice_the_units(length in 0..0x3FFF_FFFF_u32) {
            let found = room(length);
            let fits = matches!(found, Room::Fits { .. });
            prop_assert!(fits);
            if let Room::Fits { bytes } = found {
                prop_assert_eq!(units(bytes), length);
            }
        }

        #[test]
        fn the_pieces_cover_the_source(at: u32, bytes in 0..0x5_0000_u32) {
            let mut left = Unread { at, bytes };
            let mut read = 0_u32;
            while let Some((piece, rest)) = left.split() {
                prop_assert!(piece.bytes <= 0x1_0000);
                prop_assert_eq!(piece.at, at.wrapping_add(read));
                read = read.saturating_add(piece.bytes);
                left = rest;
            }
            prop_assert_eq!(read, bytes);
        }
    }
}
