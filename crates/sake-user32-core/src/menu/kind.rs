//! 項目の種類 (MFT_*) と状態 (MFS_*) の語。

use sake_save::Save;

/// 項目の種類 (MFT_*) の、ビットマップ。
pub const MFT_BITMAP: u32 = 0x0004;
/// 項目の種類の、改段 (縦の線つき)。
pub(super) const MFT_MENUBARBREAK: u32 = 0x0020;
/// 項目の種類の、改段。
pub(super) const MFT_MENUBREAK: u32 = 0x0040;
/// 項目の種類の、持ち主が描くもの。
pub const MFT_OWNERDRAW: u32 = 0x0100;
/// 項目の種類の、丸の印。
pub const MFT_RADIOCHECK: u32 = 0x0200;
/// 項目の種類の、区切り。
pub const MFT_SEPARATOR: u32 = 0x0800;
/// 項目の種類の、右から左へ並べる印。
pub const MFT_RIGHTORDER: u32 = 0x2000;
/// 項目の種類の、右寄せ (MF_HELP)。
pub const MFT_RIGHTJUSTIFY: u32 = 0x4000;
/// 項目の種類の全て。
pub const KINDS: u32 = MFT_BITMAP | MFT_MENUBARBREAK | MFT_MENUBREAK | MFT_OWNERDRAW | MFT_RADIOCHECK | MFT_SEPARATOR | MFT_RIGHTORDER | MFT_RIGHTJUSTIFY;
/// 最上段の行に並べ方を測っていない項目の種類。
pub const UNLAID_KINDS: u32 = KINDS & !(MFT_RADIOCHECK | MFT_RIGHTJUSTIFY);
/// 項目の状態 (MFS_*) の、灰色。
pub const MFS_GRAYED: u32 = 0x0001;
/// 項目の状態の、選べないもの。
pub const MFS_DISABLED: u32 = 0x0002;
/// 項目の状態の、印。
pub const MFS_CHECKED: u32 = 0x0008;
/// 項目の状態の、強調。
pub(super) const MFS_HILITE: u32 = 0x0080;
/// 項目の状態の、既定の項目。
pub const MFS_DEFAULT: u32 = 0x1000;
/// 項目の状態の全て。
pub(super) const STATES: u32 = MFS_GRAYED | MFS_DISABLED | MFS_CHECKED | MFS_HILITE | MFS_DEFAULT;
/// GetMenuState の、サブメニューの項目 (MF_POPUP)。
pub(super) const MF_POPUP: u32 = 0x0010;
/// GetMenuState の、サブメニューの項目の数を置くビットの位置。
pub(super) const COUNT_SHIFT: u32 = 8;
/// GetMenuState が答えられるサブメニューの項目の数の上限。
pub(super) const COUNT_LIMIT: usize = 0xFF;
/// GetMenuState の、Windows の絵のついたシステムメニューの項目。
pub(super) const SYSTEM_PICTURE: u32 = 0x2000_0000;

/// 項目の種類 (MFT_* の組)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
#[save(valid = |kind: &Kind| Kind::of(kind.0).is_some())]
pub struct Kind(pub(super) u32);

impl Kind {
    /// 区切り。
    pub const SEPARATOR: Kind = Kind(MFT_SEPARATOR);

    /// fType の値の種類。
    ///
    /// # 契約
    /// - 拒む: MFT_* の他のビットがあれば `None` (実機は ERROR_INVALID_PARAMETER)
    /// - 後: そのままのビット @kani(append_menu_kinds) @test(sake::guests menufields::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(bits: u32) -> Option<Kind> {
        if bits & !KINDS == 0 { Some(Kind(bits)) } else { None }
    }

    /// fType の値。
    ///
    /// # 契約
    /// - 後: [`Self::of`] へ渡したビット @kani(append_menu_kinds)
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// `flags` のどれかを持つか。
    ///
    /// # 契約
    /// - 後: 共通のビットがあれば真 @kani(append_menu_kinds)
    #[must_use]
    pub const fn has(self, flags: u32) -> bool {
        self.0 & flags != 0
    }

    /// `flags` を加えた種類。
    ///
    /// # 契約
    /// - 後: 丸の印を加えたもの @kani(append_menu_kinds)
    #[must_use]
    pub const fn with_radio(self) -> Kind {
        Kind(self.0 | MFT_RADIOCHECK)
    }
}

/// 項目の状態 (MFS_* の組)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
#[save(valid = |state: &ItemState| ItemState::of(state.0).is_some())]
pub struct ItemState(pub(super) u32);

/// 替えるビット。
#[derive(Clone, Copy, Debug)]
pub struct Mask(pub u32);

impl ItemState {
    /// fState の値の状態。
    ///
    /// # 契約
    /// - 拒む: MFS_* の他のビットがあれば `None` (実機は ERROR_INVALID_PARAMETER)
    /// - 後: そのままのビット @kani(append_menu_kinds) @test(sake::guests menufields::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(bits: u32) -> Option<ItemState> {
        if bits & !STATES == 0 { Some(ItemState(bits)) } else { None }
    }

    /// AppendMenuA などの旗 `flags` の、項目の状態のビット。
    ///
    /// # 契約
    /// - 後: MF_GRAYED・MF_DISABLED・MF_CHECKED・MF_HILITE だけ (MF_DEFAULT は見ない) @kani(append_menu_kinds) @test(sake::guests menufields::the_default_host_matches_windows)
    #[must_use]
    pub const fn flagged(flags: u32) -> ItemState {
        ItemState(flags & (STATES & !MFS_DEFAULT))
    }

    /// fState の値。
    ///
    /// # 契約
    /// - 後: [`Self::of`] へ渡したビット @kani(append_menu_kinds)
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// `flags` のどれかを持つか。
    ///
    /// # 契約
    /// - 後: 共通のビットがあれば真 @kani(append_menu_kinds)
    #[must_use]
    pub const fn has(self, flags: u32) -> bool {
        self.0 & flags != 0
    }

    /// ビット `mask` だけを `flags` のものに替えた状態。
    ///
    /// # 契約
    /// - 後: `mask` の中の MFS_* のビットは `flags` のまま、他は前のまま @kani(append_menu_kinds)
    #[must_use]
    pub const fn replaced(self, Mask(mask): Mask, flags: u32) -> ItemState {
        ItemState(self.0 & !mask | flags & mask & STATES)
    }
}
