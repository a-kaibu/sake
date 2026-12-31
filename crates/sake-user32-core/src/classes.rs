//! ウィンドウクラスの値の型。

use sake_pe::Key;
use sake_save::Save;
use sake_kernel32_core::encoding::Encoding;

use crate::classscope;
use crate::windowwords::calls::{exchanged, piece_at};

pub mod query;
pub mod register;
mod usage;
pub use usage::Usage;
#[cfg(test)]
mod tests;

/// CS_SAVEBITS。
const CS_SAVEBITS: u32 = 0x0800;
/// CS_BYTEALIGNCLIENT。
const CS_BYTEALIGNCLIENT: u32 = 0x1000;
/// CS_BYTEALIGNWINDOW。
const CS_BYTEALIGNWINDOW: u32 = 0x2000;
/// DC の持ち方を決める CS_OWNDC・CS_CLASSDC を除いた様式 (CS_VREDRAW・CS_HREDRAW・CS_DBLCLKS と上の三つ)。登録した後も SetClassLong で
/// 替えられる (guest/classlong.golden)。
pub const STYLES_WITHOUT_DC: u32 = 0x0001 | 0x0002 | 0x0008 | CS_SAVEBITS | CS_BYTEALIGNCLIENT | CS_BYTEALIGNWINDOW;
/// ウィンドウごとの追加のバイト数の上限。
pub const EXTRA_LIMIT: u32 = 1024;
/// CS_GLOBALCLASS。どのモジュールからも引けるクラス (guest/globalclass.golden)。登録した後に SetClassLong で替える値は測っていない。
pub const CS_GLOBALCLASS: u32 = 0x4000;

impl Class {
    /// 名前の見える範囲を決める登録。互換層のシステムのクラス (モジュールが 0) は全体の登録にしない。
    ///
    /// # 契約
    /// - 後: モジュールと、モジュールがあって CS_GLOBALCLASS の様式なら全体 @test(sake::guests globalclass::the_default_host_matches_windows)
    #[must_use]
    pub const fn registration(&self) -> classscope::Registration {
        classscope::Registration { instance: self.instance, global: self.instance != 0 && self.style & CS_GLOBALCLASS != 0 }
    }
}

/// ウィンドウクラス。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Class {
    /// 手続きへ渡す文字種。
    pub encoding: Encoding,
    /// 名前 (大文字にした ASCII で比べる)。
    pub key: Box<[u8]>,
    /// 登録した綴りの名前 (GetClassNameA が返す)。
    pub name: Vec<u8>,
    /// アトム。
    pub atom: u16,
    /// 登録したモジュール。
    pub instance: u32,
    /// ウィンドウの手続き。
    pub proc_addr: u32,
    /// CS_* の様式。
    pub style: u32,
    /// ウィンドウごとの追加のバイト数。
    pub window_extra: u32,
    /// クラスのアイコン (hIcon・hIconSm)。
    pub icons: ClassIcons,
    /// 背景のブラシ。
    pub background: u32,
    /// クラスのカーソル (hCursor)。
    pub cursor: u32,
    /// クラスのメニューの資源の名前 (lpszMenuName。番号か大文字にした名前)。メニューを渡さずに作るウィンドウは、
    /// クラスのモジュールのこの資源のメニューを持つ (guest/classmenu.golden)。
    pub menu_name: Option<MenuName>,
    /// このクラスのウィンドウの数と、一度でも作ったか。
    pub windows: Usage,
}

/// クラスの小さいアイコン。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Small {
    /// 渡されず、まだ作っていない。
    Missing,
    /// 登録で渡されたハンドル (hIconSm)。
    Given(u32),
    /// 大きいアイコンから作った。
    Made,
}

/// クラスのアイコンの組。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ClassIcons {
    /// 大きいアイコン (hIcon。無ければ 0)。
    pub big: u32,
    /// 小さいアイコン。
    pub small: Small,
    /// SetClassLongA (GCL_HICON) で替えたか (実機の GetClassInfoA はその後に別のハンドルを書く)。
    pub replaced: bool,
}

/// 登録で渡されたアイコン。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Registration {
    /// hIcon。
    pub big: u32,
    /// hIconSm。
    pub small: u32,
}

impl ClassIcons {
    /// アイコンの無いクラス。
    pub const NONE: ClassIcons = ClassIcons { big: 0, small: Small::Missing, replaced: false };

    /// 登録で渡されたアイコンの組。
    ///
    /// # 契約
    /// - 後: 0 の `small` は渡されなかったもの @kani(user_class_icons_registered)
    #[must_use]
    #[flux_rs::spec(fn(Registration) -> ClassIcons)]
    pub const fn registered(Registration { big, small }: Registration) -> ClassIcons {
        ClassIcons { big, small: if small == 0 { Small::Missing } else { Small::Given(small) }, replaced: false }
    }
}

/// クラスのメニューの名前 (WNDCLASSA の lpszMenuName)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum MenuName {
    /// 番号か ASCII の名前の資源の鍵。
    Key(Key),
    /// ASCII でない名前のバイト (体験版 0b71 は Shift_JIS の題名を書く)。名前つきのメニューの資源の無いモジュールでは、
    /// どの綴りとも一致しない (Windows 実機 guest/classnomenu.golden の sjis)。
    NonAscii(Vec<u8>),
}

/// クラスの追加のバイト (cbClsExtra)。長さは登録したときの数のまま。
#[derive(Clone, Debug, Default, Save)]
pub struct ClassExtra {
    /// 登録した数。
    length: u32,
    /// 中身。
    bytes: Box<[u8]>,
}

impl ClassExtra {
    /// 0 の `length` バイト。
    ///
    /// # 契約
    /// - 後: 長さが `length` で、中身は 0 @test(sake::guests classlong::the_default_host_matches_windows)
    #[must_use]
    pub fn zeroed(length: u32) -> ClassExtra {
        ClassExtra { length, bytes: vec![0; sake_num::host_len(length)].into() }
    }

    /// 登録した数。
    ///
    /// # 契約
    /// - 後: 登録した数 @test(sake::guests classlong::the_default_host_matches_windows)
    #[must_use]
    pub const fn length(&self) -> u32 {
        self.length
    }

    /// `offset` からの 4 バイトを `value` にする。
    ///
    /// # 契約
    /// - 後: 4 バイトが収まればその値になり、収まらなければ何も変えない @test(sake::guests classlong::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, [u8; 4]))]
    pub fn set_long(&mut self, offset: u32, value: [u8; 4]) {
        if let Some(bytes) = piece_at(&mut self.bytes, offset) {
            *bytes = value;
        }
    }

    /// `offset` からの 2 バイトを読み、`new` があれば替える ([`exchanged`])。
    ///
    /// # 契約
    /// - 拒む: 2 バイトが中身の外なら `None`
    /// - 後: 前の値 @test(sake::guests classlong::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, Option<u16>) -> Option<u32>)]
    pub fn word(&mut self, offset: u32, new: Option<u16>) -> Option<u32> {
        exchanged(&mut self.bytes, offset, new)
    }

    /// `offset` からの 4 バイト。
    ///
    /// # 契約
    /// - 拒む: 4 バイトが中身の外なら `None`
    /// - 後: その 4 バイト @test(sake::guests classlong::the_default_host_matches_windows)
    #[must_use]
    pub fn long(&self, offset: u32) -> Option<[u8; 4]> {
        self.bytes.get(usize::try_from(offset).ok()?..)?.first_chunk().copied()
    }
}
