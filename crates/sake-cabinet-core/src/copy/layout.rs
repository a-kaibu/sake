//! HFDI のブロックの置き場と、知らせの構造体の欄の位置。番地の幅の欄は x64 で 8 バイトになる。

use sake_winapi::word::Word;

use super::{NOTE, Store};

#[cfg(test)]
mod tests;

/// ブロックの中の、幅で位置の変わる置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Places {
    /// ファイルの名前。
    pub name: u32,
    /// 前の書庫の名前。
    pub previous: u32,
    /// 次の書庫の名前。
    pub next: u32,
    /// 次のディスクの名前。
    pub next_disk: u32,
    /// 復号の知らせの構造体 (FDIDECRYPT)。
    pub decrypt: u32,
    /// 前の書庫のディスクの名前。
    pub previous_disk: u32,
    /// 置き場の終わり。
    pub end: u32,
}

/// 幅 `word` のブロックの置き場。
///
/// # 契約
/// - 後: 知らせの構造体と置き場は重ならず、FDICreate の取る 0x804 バイトに収まる @test(prop_places_do_not_overlap)
#[must_use]
pub const fn places(word: Word) -> Places {
    match word {
        Word::Narrow => Places { name: 0x228, previous: 0x328, next: 0x428, next_disk: 0x528, decrypt: 0x628, previous_disk: 0x648, end: 0x748 },
        Word::Wide => Places { name: 0x240, previous: 0x340, next: 0x440, next_disk: 0x540, decrypt: 0x640, previous_disk: 0x678, end: 0x778 },
    }
}

/// FDINOTIFICATION の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    /// cb。
    Count,
    /// psz1。
    First,
    /// psz2。
    Second,
    /// psz3。
    Third,
    /// pv。
    User,
    /// hf。
    File,
    /// date。
    Date,
    /// time。
    Time,
    /// attribs。
    Attribs,
    /// setID。
    Set,
    /// iCabinet。
    Cabinet,
    /// iFolder。
    Folder,
    /// fdie。
    Error,
}

impl Note {
    /// 構造体の中の位置。
    ///
    /// # 契約
    /// - 後: mmsystem でなく fdi.h の並び (32 ビットは 4 バイト詰め、x64 は自然な揃え) @test(prop_places_do_not_overlap) @test(sake::guests x64fdicopy::the_default_host_matches_windows)
    #[must_use]
    pub const fn offset(self, word: Word) -> u32 {
        let (narrow, wide) = match self {
            Self::Count => (0, 0),
            Self::First => (4, 8),
            Self::Second => (8, 16),
            Self::Third => (12, 24),
            Self::User => (16, 32),
            Self::File => (20, 40),
            Self::Date => (24, 48),
            Self::Time => (26, 50),
            Self::Attribs => (28, 52),
            Self::Set => (30, 54),
            Self::Cabinet => (32, 56),
            Self::Folder => (34, 58),
            Self::Error => (36, 60),
        };
        match word {
            Word::Narrow => narrow,
            Word::Wide => wide,
        }
    }
}

/// FDIDECRYPT の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decrypt {
    /// fdidt。
    Kind,
    /// pvUser。
    User,
    /// 予備の場所の番地。
    Reserve,
    /// 予備の場所の大きさ。
    Length,
    /// setID か iFolder。
    Number,
    /// iCabinet。
    Cabinet,
    /// pbData。
    Data,
    /// cbData。
    Count,
    /// fSplit。
    Split,
    /// cbPartial。
    Partial,
}

impl Decrypt {
    /// 構造体の中の位置。
    ///
    /// # 契約
    /// - 後: fdi.h の並び @test(prop_places_do_not_overlap) @test(sake::guests x64fdidecrypt::the_default_host_matches_windows)
    #[must_use]
    pub const fn offset(self, word: Word) -> u32 {
        let (narrow, wide) = match self {
            Self::Kind => (0, 0),
            Self::User => (4, 8),
            Self::Reserve => (8, 16),
            Self::Length => (12, 24),
            Self::Number => (14, 26),
            Self::Cabinet => (16, 28),
            Self::Data => (16, 32),
            Self::Count => (20, 40),
            Self::Split => (24, 44),
            Self::Partial => (28, 48),
        };
        match word {
            Word::Narrow => narrow,
            Word::Wide => wide,
        }
    }
}

/// 番地の欄 `at` へ `value` を書くもの。32 ビットは下の 32 ビット。
///
/// # 契約
/// - 後: 幅の大きさの小さい端の値 @test(prop_places_do_not_overlap)
#[must_use]
pub fn address(at: u32, value: u64, word: Word) -> Store {
    let bytes = match word {
        Word::Narrow => sake_num::low_word(value).to_le_bytes().to_vec(),
        Word::Wide => value.to_le_bytes().to_vec(),
    };
    Store { at, bytes }
}

/// [`NOTE`] の欄 `field` の、ブロックの中の位置。
///
/// # 契約
/// - 後: 知らせの構造体の先頭に欄の位置を足したもの @test(prop_places_do_not_overlap)
#[must_use]
pub const fn noted(field: Note, word: Word) -> u32 {
    NOTE.wrapping_add(field.offset(word))
}
