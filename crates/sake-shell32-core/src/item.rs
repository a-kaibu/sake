//! 道筋から作る項目 (`SHCreateItemFromParsingName` の `IShellItem`) の中身 (guest/shellitem.golden)。
//!
//! Windows 実機で測った規則:
//! - 項目はファイルかフォルダー、ドライブの根、PC (`::{20D04FE0-…}` か空の名前)、デスクトップのどれか。親は、フォルダー、
//!   ドライブ、PC、デスクトップの順で、デスクトップの親は無い。
//! - ファイルの表示名は、知っている種類の拡張子を隠す。フォルダーの名前は隠さない。
//! - 属性は、種類と読み取り専用・隠し・システムの印から決まる。

mod attributes;
pub mod calls;
mod errors;
pub mod found;
pub(crate) mod names;
mod order;
mod parse;
pub mod parsing;
#[cfg(kani)]
mod proofs;

pub use self::errors::{Call, Read, last_error};
pub use self::attributes::{Facts, Kind, Mask, answer, attributes};
pub use self::names::{Form, NameError, display_name};
pub use self::order::{Hint, order};
pub use self::parse::{Parsed, parse};

use sake_save::Save;

use crate::itemlist::{Shown, encode, items};

/// S_OK。
pub const S_OK: u32 = 0;
/// S_FALSE。
pub const S_FALSE: u32 = 1;
/// E_FAIL。
pub const E_FAIL: u32 = 0x8000_4005;
/// E_NOINTERFACE。
pub const E_NOINTERFACE: u32 = 0x8000_4002;
/// E_NOTIMPL。
pub const E_NOTIMPL: u32 = 0x8000_4001;
/// E_INVALIDARG。
pub const E_INVALIDARG: u32 = 0x8007_0057;
/// HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND)。
pub const E_FILE_NOT_FOUND: u32 = 0x8007_0002;
/// HRESULT_FROM_WIN32(ERROR_INVALID_DRIVE)。
pub const E_NO_DRIVE: u32 = 0x8007_000F;
/// CO_E_NOTINITIALIZED。
pub const CO_E_NOTINITIALIZED: u32 = 0x8004_01F0;
/// MK_E_NOOBJECT (デスクトップの親)。
pub const MK_E_NOOBJECT: u32 = 0x8004_01E5;

/// 項目。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Item {
    /// デスクトップ。
    Desktop,
    /// PC。
    Computer,
    /// C: の根。
    Drive,
    /// C: の下のファイルかフォルダー。根からの名前 (一つ以上、記憶域の大文字と小文字)。
    Node(Vec<Vec<u16>>),
}

impl Item {
    /// 親の項目 (デスクトップには無い)。
    ///
    /// # 契約
    /// - 後: フォルダーの中は上のフォルダーかドライブ、ドライブは PC、PC はデスクトップ @test(tests::parents_climb_to_the_desktop)
    #[must_use]
    pub fn parent(&self) -> Option<Item> {
        match self {
            Item::Desktop => None,
            Item::Computer => Some(Item::Desktop),
            Item::Drive => Some(Item::Computer),
            Item::Node(parts) => {
                let (_, above) = parts.split_last()?;
                Some(if above.is_empty() { Item::Drive } else { Item::Node(above.to_vec()) })
            }
        }
    }

    /// 項目の ITEMIDLIST のバイト。
    ///
    /// # 契約
    /// - 拒む: デスクトップと、ASCII でない名前の項目は `None` (sake の項目の文字は ASCII で、他の名前の形は測っていない)
    /// - 後: 道筋を読み戻すと項目の道筋になる @test(tests::a_node_lists_as_its_path)
    #[must_use]
    pub fn id_list(&self) -> Option<Vec<u8>> {
        match self {
            Item::Desktop => None,
            Item::Computer => encode(&items(Shown::Computer)),
            Item::Drive => encode(&items(Shown::Under(&[]))),
            Item::Node(parts) => {
                let mut names = Vec::with_capacity(parts.len());
                for part in parts {
                    let mut name = String::with_capacity(part.len());
                    for &unit in part {
                        name.push(u8::try_from(unit).ok().filter(u8::is_ascii).map(char::from)?);
                    }
                    names.push(name);
                }
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                encode(&items(Shown::Under(&names)))
            }
        }
    }
}

#[cfg(test)]
mod tests;
