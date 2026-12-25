//! 画素の他に絵のファイルに書かれている情報 (メタデータ) の塊: Windows の IWICMetadataQueryReader が並べる名前と値。
//!
//! 塊の並びと値の読み方は全て Windows 実機 (guest/wickinds.golden) で測った。中身を測っていない塊は [`Entry::Unmeasured`] にする。

mod gif;
mod jpeg;
mod number;
mod png;
mod query;
#[cfg(test)]
mod tests;

use sake_save::Save;
use std::rc::Rc;

pub use self::query::{Answer, Found, Miss, Place};

use super::{Container, Fault};

/// 塊の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// PNG の sRGB。
    #[save(1)]
    Srgb,
    /// PNG の gAMA。
    #[save(2)]
    Gama,
    /// PNG の cHRM。
    #[save(3)]
    Chrm,
    /// PNG の tEXt。
    #[save(4)]
    Text,
    /// PNG の bKGD。
    #[save(5)]
    Bkgd,
    /// PNG の tIME。
    #[save(6)]
    Time,
    /// PNG の iTXt。
    #[save(7)]
    Itxt,
    /// PNG の hIST。
    #[save(8)]
    Hist,
    /// PNG の iCCP。
    #[save(9)]
    Iccp,
    /// iTXt の中の、空の XMP。
    #[save(10)]
    Xmp,
    /// 中身を読まない塊。
    #[save(11)]
    Unknown,
    /// JPEG の JFIF の見出し。
    #[save(12)]
    App0,
    /// JPEG の注釈。
    #[save(13)]
    Com,
    /// JPEG の 1 番の量子化の表。
    #[save(14)]
    Chrominance,
    /// JPEG の 0 番の量子化の表。
    #[save(15)]
    Luminance,
    /// GIF の画面の見出し。
    #[save(16)]
    Screen,
    /// GIF の応用の拡張。
    #[save(17)]
    Application,
    /// GIF の注釈の拡張。
    #[save(18)]
    Comment,
    /// GIF の絵の見出し。
    #[save(19)]
    Image,
    /// GIF の絵の扱いの拡張。
    #[save(20)]
    Control,
}

impl Kind {
    /// 全ての種類。
    pub const ALL: [Kind; 20] = [
        Kind::Srgb,
        Kind::Gama,
        Kind::Chrm,
        Kind::Text,
        Kind::Bkgd,
        Kind::Time,
        Kind::Itxt,
        Kind::Hist,
        Kind::Iccp,
        Kind::Xmp,
        Kind::Unknown,
        Kind::App0,
        Kind::Com,
        Kind::Chrominance,
        Kind::Luminance,
        Kind::Screen,
        Kind::Application,
        Kind::Comment,
        Kind::Image,
        Kind::Control,
    ];

    /// 問い合わせで使う名前。
    ///
    /// # 契約
    /// - 後: 種類ごとに違う名前 @test(kinds_have_their_own_names)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Kind::Srgb => "sRGB",
            Kind::Gama => "gAMA",
            Kind::Chrm => "cHRM",
            Kind::Text => "tEXt",
            Kind::Bkgd => "bKGD",
            Kind::Time => "tIME",
            Kind::Itxt => "iTXt",
            Kind::Hist => "hIST",
            Kind::Iccp => "iCCP",
            Kind::Xmp => "xmp",
            Kind::Unknown => "unknown",
            Kind::App0 => "app0",
            Kind::Com => "com",
            Kind::Chrominance => "chrominance",
            Kind::Luminance => "luminance",
            Kind::Screen => "logscrdesc",
            Kind::Application => "appext",
            Kind::Comment => "commentext",
            Kind::Image => "imgdesc",
            Kind::Control => "grctlext",
        }
    }

    /// 塊の GUID (メモリの並び)。
    ///
    /// # 契約
    /// - 後: Windows の塊の GUID (guest/wickinds.golden) @test(kinds_have_the_guids_of_windows)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[must_use]
    pub const fn guid(self) -> [u8; 16] {
        match self {
            Kind::Srgb => [0x36, 0xfd, 0x15, 0xc1, 0x6f, 0xcc, 0x3f, 0x4e, 0x83, 0x63, 0x52, 0x4b, 0x87, 0xc6, 0xb0, 0xd9],
            Kind::Gama => [0xa5, 0x35, 0x09, 0xf0, 0x5d, 0x1d, 0xd1, 0x4c, 0x81, 0xb2, 0x93, 0x24, 0xd7, 0xec, 0xa7, 0x81],
            Kind::Chrm => [0x5b, 0x65, 0xb3, 0x9d, 0x42, 0x28, 0xb3, 0x44, 0x80, 0x67, 0x12, 0xe9, 0xb3, 0x75, 0x55, 0x6a],
            Kind::Text => [0x36, 0x89, 0x8d, 0x56, 0xa9, 0xc0, 0x23, 0x49, 0x90, 0x5d, 0xdf, 0x2b, 0x38, 0x23, 0x8f, 0xbc],
            Kind::Bkgd => [0x71, 0x35, 0x4d, 0xe1, 0x47, 0x6b, 0xea, 0x4d, 0xb6, 0x0a, 0x87, 0xce, 0x0a, 0x78, 0xdf, 0xb7],
            Kind::Time => [0x2d, 0xae, 0x00, 0x6b, 0x4b, 0xe2, 0x0a, 0x46, 0x98, 0xb6, 0x87, 0x8b, 0xd0, 0x30, 0x72, 0xfd],
            Kind::Itxt => [0x29, 0xc7, 0xbe, 0xc2, 0x68, 0x0b, 0x77, 0x4b, 0xaa, 0x0e, 0x62, 0x95, 0xa6, 0xac, 0x18, 0x14],
            Kind::Hist => [0xda, 0x82, 0x9a, 0xc5, 0x74, 0xdb, 0xa4, 0x48, 0xbd, 0x6a, 0xb6, 0x9c, 0x49, 0x31, 0xef, 0x95],
            Kind::Iccp => [0xab, 0x49, 0x43, 0xeb, 0x85, 0xb6, 0x0f, 0x45, 0x91, 0xb5, 0xe8, 0x02, 0xe8, 0x92, 0x53, 0x6c],
            Kind::Xmp => [0x38, 0xcc, 0x5a, 0xbb, 0x16, 0xf2, 0xec, 0x4c, 0xa6, 0xc5, 0x5f, 0x6e, 0x73, 0x97, 0x63, 0xa9],
            Kind::Unknown => [0x2f, 0x59, 0x5e, 0xa4, 0x78, 0x90, 0x7c, 0x4a, 0xad, 0xb5, 0x4e, 0xdc, 0x4f, 0xd6, 0x1b, 0x1f],
            Kind::App0 => [0x28, 0x70, 0x00, 0x79, 0x8d, 0x26, 0xd6, 0x45, 0xa3, 0xc2, 0x35, 0x4e, 0x6a, 0x50, 0x4b, 0xc9],
            Kind::Com => [0x33, 0x5f, 0x0e, 0x22, 0xd3, 0xaf, 0x4e, 0x47, 0x9d, 0x31, 0x7d, 0x4f, 0xe7, 0x30, 0xf5, 0x57],
            Kind::Chrominance => [0xcf, 0x0d, 0x3d, 0xf7, 0xc6, 0xce, 0x85, 0x4f, 0x9b, 0x0e, 0x1c, 0x39, 0x56, 0xb1, 0xbe, 0xf7],
            Kind::Luminance => [0x07, 0x80, 0x90, 0x86, 0xfc, 0xed, 0x60, 0x48, 0x8d, 0x4b, 0x4e, 0xe6, 0xe8, 0x3e, 0x60, 0x58],
            Kind::Screen => [0x1e, 0x03, 0x56, 0xe2, 0x99, 0x62, 0x29, 0x49, 0xb9, 0x8d, 0x5a, 0xc8, 0x84, 0xaf, 0xba, 0x92],
            Kind::Application => [0xc2, 0x3d, 0x04, 0x2e, 0x67, 0xc9, 0x05, 0x4e, 0x87, 0x5e, 0x61, 0x8b, 0xf6, 0x7e, 0x85, 0xc3],
            Kind::Comment => [0xe0, 0xe0, 0xb6, 0xc4, 0xb4, 0xcf, 0xd3, 0x4a, 0xab, 0x33, 0x9a, 0xad, 0x23, 0x55, 0xa3, 0x4a],
            Kind::Image => [0x86, 0xb0, 0x2b, 0xbd, 0x52, 0x4d, 0xdd, 0x48, 0x96, 0x77, 0xdb, 0x48, 0x3e, 0x85, 0xae, 0x8f],
            Kind::Control => [0xd8, 0xca, 0x25, 0x2a, 0xeb, 0xde, 0x69, 0x4c, 0xa7, 0x88, 0x0e, 0xc2, 0x26, 0x6d, 0xca, 0xfd],
        }
    }
}

/// 塊の中の値の名前。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Name {
    /// 決まった言葉。
    #[save(1)]
    Word(#[save(1)] String),
    /// ファイルに書かれた、ANSI の文字列。
    #[save(2)]
    Text(#[save(1)] Vec<u8>),
    /// 番号。
    #[save(3)]
    Number(#[save(1)] u16),
    /// 名前が無い。
    #[save(4)]
    Nothing,
}

/// 値。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Value {
    /// 値が無い (VT_EMPTY)。
    #[save(1)]
    Empty,
    /// 真偽 (VT_BOOL)。
    #[save(2)]
    Flag(#[save(1)] bool),
    /// 8 ビットの数 (VT_UI1)。
    #[save(3)]
    Byte(#[save(1)] u8),
    /// 16 ビットの数 (VT_UI2)。
    #[save(4)]
    Short(#[save(1)] u16),
    /// 32 ビットの数 (VT_UI4)。
    #[save(5)]
    Long(#[save(1)] u32),
    /// 8 ビットの数の並び (VT_VECTOR | VT_UI1)。
    #[save(6)]
    Bytes(#[save(1)] Vec<u8>),
    /// 16 ビットの数の並び (VT_VECTOR | VT_UI2)。
    #[save(7)]
    Shorts(#[save(1)] Vec<u16>),
    /// 中身を決めないバイト列 (VT_BLOB)。
    #[save(8)]
    Blob(#[save(1)] Vec<u8>),
    /// ANSI の文字列 (VT_LPSTR)。
    #[save(9)]
    Text(#[save(1)] Vec<u8>),
    /// UTF-16 の文字列 (VT_LPWSTR)。
    #[save(10)]
    Wide(#[save(1)] Vec<u16>),
    /// 入れ子の塊 (VT_UNKNOWN)。
    #[save(11)]
    Block(#[save(1)] Rc<Block>),
}

/// 名前の付いた値。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Item {
    /// 名前。
    #[save(1)]
    pub name: Name,
    /// 値。
    #[save(2)]
    pub value: Value,
}

/// 塊。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Block {
    /// 種類。
    #[save(1)]
    pub kind: Kind,
    /// 値。
    #[save(2)]
    pub items: Vec<Item>,
    /// 名前の終わりの無い tEXt。値を並べると、初めに一度だけ失敗する。
    #[save(3)]
    pub broken: bool,
}

/// ファイルに並ぶ塊の一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Entry {
    /// 読めた塊。
    #[save(1)]
    Block(#[save(1)] Rc<Block>),
    /// 読めない塊。ここより先へは進めない。
    #[save(2)]
    Broken(#[save(1)] Fault),
    /// Windows の読み方を測っていない塊。
    #[save(3)]
    Unmeasured,
}

/// ファイル全体か一つの絵の、塊の並び。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Meta {
    /// 入れ物。
    #[save(1)]
    pub container: Container,
    /// 塊。
    #[save(2)]
    pub entries: Vec<Entry>,
    /// 塊を初めて探すと、ファイルを読み進める入れ物なら、読み終える位置。
    #[save(3)]
    pub end: Option<u64>,
}

impl Meta {
    /// `picture` 番目の絵 (`None` ならファイル全体) の塊。
    ///
    /// # 契約
    /// - 前: `data` は `container` の、読めたファイル @caller
    /// - 拒む: 塊の並びを持たない入れ物 (BMP と、GIF でないファイルの全体) は `None` @test(files_without_blocks_have_no_reader)
    /// - 後: Windows の並べる順の塊 @test(blocks_match_windows)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも
    #[must_use]
    pub fn read(data: &[u8], container: Container, picture: Option<u32>) -> Option<Meta> {
        match (container, picture) {
            (Container::Gif, _) => Some(Meta { container, entries: gif::blocks(data, picture), end: None }),
            (Container::Jpeg, Some(_)) => Some(Meta { container, entries: jpeg::blocks(data), end: None }),
            (Container::Png, Some(_)) => {
                let (entries, end) = png::blocks(data);
                Some(Meta { container, entries, end: u64::try_from(end).ok() })
            }
            (Container::Bmp, _) | (Container::Jpeg | Container::Png, None) => None,
        }
    }
}

/// `items` を持つ塊。
///
/// # 契約
/// - 後: 名前と値の順をそのまま持つ、壊れていない塊 @test(blocks_match_windows)
///
/// 篩型で絞らない: 名前と値はどれでも (持つだけ)
fn block(kind: Kind, items: Vec<(&'static str, Value)>) -> Entry {
    let items = items.into_iter().map(|(name, value)| Item { name: Name::Word(name.to_owned()), value }).collect();
    Entry::Block(Rc::new(Block { kind, items, broken: false }))
}

/// 中身を読まない塊。
///
/// # 契約
/// - 後: 名前の無い一つの値に `raw` を持つ塊 @test(blocks_match_windows)
///
/// 篩型で絞らない: 中身はどのバイト列でも (持つだけ)
fn unknown(raw: &[u8]) -> Entry {
    Entry::Block(Rc::new(Block { kind: Kind::Unknown, items: vec![Item { name: Name::Nothing, value: Value::Blob(raw.to_vec()) }], broken: false }))
}

/// 初めの NUL までの文字列。
///
/// # 契約
/// - 後: NUL より前。無ければ全て @test(blocks_match_windows)
///
/// 篩型で絞らない: 中身はどのバイト列でも
fn text(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().copied().take_while(|&byte| byte != 0).collect()
}
