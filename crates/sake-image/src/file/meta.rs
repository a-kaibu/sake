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

mod kind;

pub use kind::{Kind};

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
fn block(kind: Kind, items: Vec<(&'static str, Value)>) -> Entry {
    let items = items.into_iter().map(|(name, value)| Item { name: Name::Word(name.to_owned()), value }).collect();
    Entry::Block(Rc::new(Block { kind, items, broken: false }))
}

/// 中身を読まない塊。
///
/// # 契約
/// - 後: 名前の無い一つの値に `raw` を持つ塊 @test(blocks_match_windows)
fn unknown(raw: &[u8]) -> Entry {
    Entry::Block(Rc::new(Block { kind: Kind::Unknown, items: vec![Item { name: Name::Nothing, value: Value::Blob(raw.to_vec()) }], broken: false }))
}

/// 初めの NUL までの文字列。
///
/// # 契約
/// - 後: NUL より前。無ければ全て @test(blocks_match_windows)
fn text(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().copied().take_while(|&byte| byte != 0).collect()
}
