//! メニューの項目の行き先 (番号・サブメニュー・区切り) と、ModifyMenuA・SetMenuItemInfoA による取り替え。

/// メニューの項目の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// WM_COMMAND の番号。
    Command(u16),
    /// サブメニューのハンドル (番号の無い項目)。
    Popup(u32),
    /// SetMenuItemInfoA の MIIM_SUBMENU で番号の項目につないだサブメニュー。Windows 実機 (guest/menuinfo.golden) は番号を覚えたままで、
    /// 番号でも見つけ、サブメニューを外せば番号の項目に戻る。
    Linked {
        /// 項目の番号。
        id: u16,
        /// サブメニューのハンドル。
        sub: u32,
        /// 外せば区切りに戻るか (区切りにつないだもの)。
        separator: bool,
    },
    /// 区切り (MF_SEPARATOR) と番号。Windows 実機 (guest/menusep.golden) は名前の空の資源の項目と AppendMenuA の
    /// MF_SEPARATOR を区切りにし、番号で探すとき (MF_BYCOMMAND) は WM_COMMAND の項目と同じく番号で見つける。
    Separator(u16),
}

impl Target {
    /// 項目のサブメニューのハンドル。
    ///
    /// # 契約
    /// - 拒む: サブメニューの無い項目は `None`
    /// - 後: サブメニューの項目なら、番号の有無に依らずそのハンドル @kani(linked_menu_targets) @test(sake::guests menuinfo::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
    #[flux_rs::spec(fn(Self) -> Option<u32>)]
    pub const fn submenu(self) -> Option<u32> {
        match self {
            Self::Popup(sub) | Self::Linked { sub, .. } => Some(sub),
            Self::Command(_) | Self::Separator(_) => None,
        }
    }
}

/// SetMenuItemInfoA の MIIM_SUBMENU が行き先 `before` の項目を `sub` (外すなら `None`) につないだ後の行き先と、壊すサブメニュー。
///
/// # 契約
/// - 拒む: 番号の無いサブメニューの項目は `None` (測っていない)
/// - 後: 番号は変わらず、サブメニューは `sub`。外せば元の番号の項目か区切りに戻る。前のサブメニューが `sub` と違えばそれを壊す @kani(linked_menu_targets) @test(sake::guests menuinfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号とハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(Target, Option<u32>) -> Option<(Target, Option<u32>)>)]
pub(super) const fn linked(before: Target, sub: Option<u32>) -> Option<(Target, Option<u32>)> {
    let (id, separator) = match before {
        Target::Command(id) => (id, false),
        Target::Separator(id) => (id, true),
        Target::Linked { id, separator, .. } => (id, separator),
        Target::Popup(_) => return None,
    };
    let after = match sub {
        Some(sub) => Target::Linked { id, sub, separator },
        None if separator => Target::Separator(id),
        None => Target::Command(id),
    };
    let dropped = match (before.submenu(), sub) {
        (Some(old), Some(new)) if old == new => None,
        (old, _) => old,
    };
    Some((after, dropped))
}

/// ModifyMenuA が行き先 `before` の項目を `after` に取り替えた後の行き先と、壊すサブメニュー。
///
/// # 契約
/// - 後: 前がサブメニューで `after` がサブメニューでなければ、前のサブメニューのまま。別のサブメニューに替えたときだけ前のものを壊す @kani(modified_menu_targets) @test(sake::guests menuedit::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号とハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(Target, Target) -> (Target, Option<u32>))]
pub(super) const fn replaced(before: Target, after: Target) -> (Target, Option<u32>) {
    match (before, after) {
        (Target::Popup(old) | Target::Linked { sub: old, .. }, Target::Popup(new) | Target::Linked { sub: new, .. }) => (after, if old == new { None } else { Some(old) }),
        (Target::Popup(_) | Target::Linked { .. }, Target::Command(_) | Target::Separator(_)) => (before, None),
        (Target::Command(_) | Target::Separator(_), _) => (after, None),
    }
}
