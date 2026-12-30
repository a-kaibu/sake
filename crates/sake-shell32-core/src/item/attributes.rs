//! 項目の属性 (`IShellItem::GetAttributes`、SFGAO)。

use super::names::{dot, listed};
use super::{Item, S_FALSE, S_OK};

/// ファイルかフォルダーの事実。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// フォルダー。
    pub folder: bool,
    /// 中にフォルダーがある。
    pub subfolders: bool,
    /// FILE_ATTRIBUTE_READONLY。
    pub readonly: bool,
    /// FILE_ATTRIBUTE_HIDDEN。
    pub hidden: bool,
    /// FILE_ATTRIBUTE_SYSTEM。
    pub system: bool,
}

/// 項目の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// ファイルかフォルダー。
    Node(Facts),
    /// C: の根。
    Drive,
    /// PC。
    Computer,
    /// デスクトップ。
    Desktop,
}

impl Kind {
    /// 隠しのフォルダーの中にある物として見た種類。
    ///
    /// # 契約
    /// - 後: `hidden` ならファイルとフォルダーは隠しになり、他は変わらない @test(tests::marks_only_add_bits)
    #[must_use]
    pub const fn beneath(self, hidden: bool) -> Self {
        match self {
            Self::Node(facts) => Self::Node(Facts { hidden: facts.hidden || hidden, ..facts }),
            Self::Drive | Self::Computer | Self::Desktop => self,
        }
    }
}

/// 普通のファイル。
const FILE: u32 = 0x4040_0177;
/// ブラウザで開く文書。
const BROWSABLE: u32 = 0x0800_0000;
/// ショートカット。
const LINK: u32 = 0x0001_0000;
/// 圧縮フォルダーとして開くファイル。
const ARCHIVE: u32 = 0xE840_0177;
/// 中にフォルダーの無いフォルダー。
const FOLDER: u32 = 0x7280_017F;
/// 中にフォルダーがある。
const HAS_SUBFOLDER: u32 = 0x8000_0000;
/// 読み取り専用のファイル。
const READONLY: u32 = 0x0004_0000;
/// 隠し (GHOSTED と NONENUMERATED も付く)。
const HIDDEN: u32 = 0x0018_8000;
/// システムのファイル。
const SYSTEM: u32 = 0x0000_1000;

const ARCHIVES: &str = "zip cab 7z rar gz tar";
const BROWSED: &str = "htm html";
const LINKS: &str = "url lnk pif";

/// 名前 `name` のファイルの、印の無い属性。拡張子を測っていなければ `None`。
fn file(name: &[u16]) -> Option<u32> {
    let Some(extension) = dot(name).and_then(|at| name.get(at.checked_add(1)?..)) else {
        return Some(FILE);
    };
    if listed(ARCHIVES, extension) {
        Some(ARCHIVE)
    } else if listed(BROWSED, extension) {
        Some(FILE | BROWSABLE)
    } else if listed(LINKS, extension) {
        Some(FILE | LINK)
    } else {
        (listed(super::names::HIDDEN, extension) || listed(super::names::SHOWN, extension)).then_some(FILE)
    }
}

/// 項目 `item` (種類 `kind`) の全ての属性。
///
/// # 契約
/// - 拒む: 測っていない拡張子のファイルは `None`
/// - 後: 隠しはファイルもフォルダーも、読み取り専用とシステムはファイルだけに効く @test(tests::marks_only_add_bits)
#[must_use]
pub fn attributes(item: &Item, kind: Kind) -> Option<u32> {
    let facts = match kind {
        Kind::Computer => return Some(0xB000_0174),
        Kind::Desktop => return Some(0xF080_0048),
        Kind::Drive => return Some(0xF080_015D),
        Kind::Node(facts) => facts,
    };
    let hidden = if facts.hidden { HIDDEN } else { 0 };
    if facts.folder {
        let below = if facts.subfolders { HAS_SUBFOLDER } else { 0 };
        return Some(FOLDER | below | hidden);
    }
    let Item::Node(parts) = item else {
        return None;
    };
    let base = file(parts.last()?)?;
    let readonly = if facts.readonly { READONLY } else { 0 };
    let system = if facts.system { SYSTEM } else { 0 };
    Some(base | hidden | readonly | system)
}

/// 問う印。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mask(pub u32);

/// 問う印 `mask` への答え: 問うた印が全て立てば S_OK、他は S_FALSE。出力する印は `full & mask`。
///
/// # 契約
/// - 後: 出力は `mask` の内 @test(tests::the_answer_stays_inside_the_mask)
#[must_use]
pub const fn answer(full: u32, Mask(mask): Mask) -> (u32, u32) {
    let found = full & mask;
    (if found == mask { S_OK } else { S_FALSE }, found)
}
