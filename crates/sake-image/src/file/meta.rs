//! 画素の他に絵のファイルに書かれている情報 (メタデータ) の塊: Windows の IWICMetadataQueryReader が並べる名前と値。
//!
//! 塊の並びと値の読み方は全て Windows 実機 (guest/wickinds.golden) で測った。中身を測っていない塊は [`Entry::Unmeasured`] にする。

mod exif;
mod gif;
pub use self::gif::{GifPart, Label};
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

mod kind;
mod namespace;
mod xmp;
mod scalar;

pub use scalar::Scalar;

pub use kind::{Kind};

/// 塊の中の値の名前。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Name {
    /// 決まった言葉。
    Word(String),
    /// ファイルに書かれた、ANSI の文字列。
    Text(Vec<u8>),
    /// 番号。
    Number(u16),
    /// XMP の名前。
    Property(Property),
    /// XMP の並びの番目。
    Index(u32),
    /// 名前が無い。
    Nothing,
}

/// XMP の値の名前。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Property {
    /// 名前空間。無ければ空。
    pub uri: String,
    /// 名前。
    pub local: String,
}

impl Name {
    /// 名前の並びに書く名前 (一文字が一バイト)。
    ///
    /// # 契約
    /// - 後: 問い合わせに書くとこの名前を指す書き方 @test(blocks_match_windows) @test(sake_image::file::meta::tests::xmp::xmp_properties_are_listed_as_windows)
    #[must_use]
    pub fn spelled(&self) -> Vec<u8> {
        match self {
            Name::Word(word) => format!("/{word}").into_bytes(),
            Name::Text(key) => [b"/{str=", key.as_slice(), b"}"].concat(),
            Name::Number(number) => format!("/{{ushort={number}}}").into_bytes(),
            Name::Property(property) if property.uri.is_empty() => format!("/{}", property.local).into_bytes(),
            Name::Property(property) => format!("/{}:{}", namespace::written(&property.uri), property.local).into_bytes(),
            Name::Index(at) => format!("/{{ulong={at}}}").into_bytes(),
            Name::Nothing => b"/{}".to_vec(),
        }
    }
}

/// 値。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Value {
    /// 値が無い (VT_EMPTY)。
    Empty,
    /// 真偽 (VT_BOOL)。
    Flag(bool),
    /// 8 ビットの数 (VT_UI1)。
    Byte(u8),
    /// 16 ビットの数 (VT_UI2)。
    Short(u16),
    /// 32 ビットの数 (VT_UI4)。
    Long(u32),
    /// 8 ビットの数の並び (VT_VECTOR | VT_UI1)。
    Bytes(Vec<u8>),
    /// 16 ビットの数の並び (VT_VECTOR | VT_UI2)。
    Shorts(Vec<u16>),
    /// 中身を決めないバイト列 (VT_BLOB)。
    Blob(Vec<u8>),
    /// ANSI の文字列 (VT_LPSTR)。
    Text(Vec<u8>),
    /// UTF-16 の文字列 (VT_LPWSTR)。
    Wide(Vec<u16>),
    /// 型のある数一つ。小さい桁からの 8 バイトまで。
    Number(Scalar, u64),
    /// 型のある数の並び。小さい桁から詰めたバイト列。
    Numbers(Scalar, Vec<u8>),
    /// ANSI の文字列の並び (VT_VECTOR | VT_LPSTR)。
    Texts(Vec<Vec<u8>>),
    /// 入れ子の塊 (VT_UNKNOWN)。
    Block(Rc<Block>),
}

/// 名前の付いた値。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Item {
    /// 名前。
    pub name: Name,
    /// 値。
    pub value: Value,
}

/// 塊。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Block {
    /// 種類。
    pub kind: Kind,
    /// 値。
    pub items: Vec<Item>,
    /// 名前の終わりの無い tEXt。値を並べると、初めに一度だけ失敗する。
    pub broken: bool,
    /// 中身をまだ読んでいない塊の番目。値を尋ねる前に読んで組み直す。
    pub unread: Option<u32>,
}

/// ファイルに並ぶ塊の一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Entry {
    /// 読めた塊。
    Block(Rc<Block>),
    /// 読めない塊。ここより先へは進めない。
    Broken(Fault),
    /// Windows の読み方を測っていない塊。
    Unmeasured,
}

/// ファイル全体か一つの絵の、塊の並び。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Meta {
    /// 入れ物。
    pub container: Container,
    /// 塊。
    pub entries: Vec<Entry>,
    /// 塊を初めて探すと、ファイルを読み進める入れ物なら、読み終える位置。
    pub end: Option<u64>,
}

impl Meta {
    /// GIF の流れから読んだ画面の見出し `head` と区画 `parts` からの、`picture` の塊。
    ///
    /// # 契約
    /// - 後: ファイルから読んだときと同じ並び @test(blocks_match_windows) @test(unread_parts_are_unmeasured)
    #[must_use]
    pub fn gif<'a>(head: [u8; 13], parts: impl Iterator<Item = GifPart<'a>>, picture: Option<u32>) -> Meta {
        Meta { container: Container::Gif, entries: gif::assembled(head, parts, picture), end: None }
    }

    /// `picture` 番目の絵 (`None` ならファイル全体) の塊。
    ///
    /// # 契約
    /// - 前: `data` は `container` の、読めたファイル @caller
    /// - 拒む: 塊の並びを持たない入れ物 (BMP と、GIF でないファイルの全体) は `None` @test(files_without_blocks_have_no_reader)
    /// - 後: Windows の並べる順の塊 @test(blocks_match_windows)
    #[must_use]
    pub fn read(data: &[u8], container: Container, picture: Option<u32>) -> Option<Meta> {
        match (container, picture) {
            (Container::Gif, _) => Some(Meta { container, entries: gif::blocks(data, picture), end: None }),
            (Container::Jpeg, Some(_)) => Some(Meta { container, entries: jpeg::blocks(data), end: None }),
            (Container::Png, Some(_)) => {
                let (entries, end) = png::blocks(data);
                Some(Meta { container, entries, end: u64::try_from(end).ok() })
            }
            (Container::Bmp | Container::Ico | Container::Tiff, _) | (Container::Jpeg | Container::Png, None) => None,
        }
    }
}

/// `items` を持つ塊。
///
/// # 契約
/// - 後: 名前と値の順をそのまま持つ、壊れていない塊 @test(blocks_match_windows)
fn block(kind: Kind, items: Vec<(&'static str, Value)>) -> Entry {
    let items = items.into_iter().map(|(name, value)| Item { name: Name::Word(name.to_owned()), value }).collect();
    Entry::Block(Rc::new(Block { kind, items, broken: false, unread: None }))
}

/// 中身を読まない塊。
///
/// # 契約
/// - 後: 名前の無い一つの値に `raw` を持つ塊 @test(blocks_match_windows)
fn unknown(raw: &[u8]) -> Entry {
    Entry::Block(Rc::new(Block { kind: Kind::Unknown, items: vec![Item { name: Name::Nothing, value: Value::Blob(raw.to_vec()) }], broken: false, unread: None }))
}

/// 初めの NUL までの文字列。
///
/// # 契約
/// - 後: NUL より前。無ければ全て @test(blocks_match_windows)
fn text(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().copied().take_while(|&byte| byte != 0).collect()
}
