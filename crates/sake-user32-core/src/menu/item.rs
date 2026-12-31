//! メニューの項目の欄と、その書き換え。
//!
//! Windows 実機 (guest/menufields.golden・menuchange.golden・menuload.golden) の項目は、どの関数で作っても同じ欄 (番号・サブメニュー・種類・状態・
//! 名前・ビットマップ・印のビットマップ・データ) を持ち、書き換えはどれも「渡した欄だけを替え、整える」([`Item::apply`]):
//! - 名前もビットマップも無く、区切りでも持ち主が描くものでもない項目は、種類が区切りだけになる (改段などの他の種類は消える)。
//! - 区切りの状態にはいつも MFS_GRAYED と MFS_DISABLED が付く (種類が区切りでなくなっても、状態は残る)。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use super::kind::{COUNT_LIMIT, COUNT_SHIFT, MF_POPUP, SYSTEM_PICTURE};
pub use super::kind::{ItemState, KINDS, Kind, MFS_CHECKED, MFS_DEFAULT, MFS_DISABLED, MFS_GRAYED, MFT_BITMAP, MFT_OWNERDRAW, MFT_RADIOCHECK, MFT_RIGHTJUSTIFY, MFT_RIGHTORDER, MFT_SEPARATOR, Mask, UNLAID_KINDS};

/// 項目の印の絵 (SetMenuItemBitmaps・MIIM_CHECKMARKS) のビットマップ。無ければ 0。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Marks {
    /// 印のあるときの絵。
    pub checked: u32,
    /// 印の無いときの絵。
    pub unchecked: u32,
}

/// メニューの項目。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Item {
    /// 番号 (MF_POPUP で足したサブメニューの項目はサブメニューのハンドル)。
    pub id: u32,
    /// サブメニュー。
    pub sub: Option<u32>,
    /// 種類。
    pub kind: Kind,
    /// 状態。
    pub state: ItemState,
    /// 名前 (UTF-16)。
    pub text: Option<Vec<u16>>,
    /// ビットマップ (hbmpItem。無ければ 0)。
    pub bitmap: u32,
    /// 印の絵。
    pub marks: Marks,
    /// アプリケーションの項目のデータ (dwItemData)。
    pub data: u32,
    /// Windows の絵 (HBMMENU_POPUP_*) のついたシステムメニューの項目か。Windows 実機 (guest/sysmenuthick.golden) の
    /// GetMenuState は、SC_RESTORE・SC_MINIMIZE・SC_MAXIMIZE・SC_CLOSE の項目に 0x20000000 を足す。
    pub picture: bool,
    /// メニューの行の項目として計った (WM_UAHMEASUREMENUITEM を送った) か。Windows 実機 (guest/setmenu.golden・
    /// setmenuerr.golden) は、メニューの行を並べ直すとき (SetMenu・DrawMenuBar) WM_UAHINITMENU を送り、計っていない
    /// 項目だけに WM_UAHMEASUREMENUITEM を送る。書き換えた項目は計っていないことになる (最上段の項目の印を変えると、
    /// その一つを計り直す)。
    pub measured: bool,
}

/// 項目に付ける名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Label {
    /// 名前を外す (NULL)。
    Null,
    /// UTF-16 の名前。
    Units(Vec<u16>),
}

impl Label {
    /// 名前 (無ければ外す)。
    ///
    /// # 契約
    /// - 後: `None` は `Null`、他は `Units` @test(only_system_items_have_unknown_names)
    #[must_use]
    pub fn of(text: Option<Vec<u16>>) -> Label {
        text.map(Label::Units).absent(Absent::Omitted, Label::Null)
    }
}

/// 書き換える欄 (`None` は前のまま)。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fields {
    /// 番号。
    pub id: Option<u32>,
    /// サブメニュー (hSubMenu と同じく、0 は外す)。
    pub sub: Option<u32>,
    /// 種類。
    pub kind: Option<Kind>,
    /// 状態。
    pub state: Option<ItemState>,
    /// 名前。
    pub text: Option<Label>,
    /// ビットマップ。
    pub bitmap: Option<u32>,
    /// 印の絵。
    pub marks: Option<Marks>,
    /// データ。
    pub data: Option<u32>,
}

impl Item {
    /// 欄 `fields` を書き換えて整え、外れたサブメニュー (壊すもの) を返す。
    ///
    /// # 契約
    /// - 拒む: 壊すサブメニューが無ければ `None` (欄は替わる)
    /// - 後: 渡した欄だけが替わり、[`settled`] の種類と状態になる。計っていないことになる。別のサブメニューに替えたか外したら、前のサブメニュー @kani(linked_menu_targets) @kani(menu_info_changes) @kani(menu_info_items) @kani(user_full_menu_item_shape) @test(sake::guests menufields::the_default_host_matches_windows) @test(sake::guests menuchange::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Fields) -> Option<u32>)]
    pub fn apply(&mut self, fields: Fields) -> Option<u32> {
        let before = self.sub;
        self.id = fields.id.absent(Absent::Omitted, self.id);
        if let Some(sub) = fields.sub {
            self.sub = (sub != 0).then_some(sub);
        }
        match fields.text {
            Some(Label::Units(text)) => self.text = Some(text),
            Some(Label::Null) => self.text = None,
            None => {}
        }
        self.bitmap = fields.bitmap.absent(Absent::Omitted, self.bitmap);
        self.marks = fields.marks.absent(Absent::Omitted, self.marks);
        self.data = fields.data.absent(Absent::Omitted, self.data);
        let shown = self.text.is_some() || self.bitmap != 0;
        (self.kind, self.state) = settled(fields.kind.absent(Absent::Omitted, self.kind), fields.state.absent(Absent::Omitted, self.state), shown);
        self.measured = false;
        dropped(before, self.sub)
    }

    /// 欄 `fields` の新しい項目。
    ///
    /// # 契約
    /// - 後: 空の項目に [`Self::apply`] したもの @test(sake::guests menufields::the_default_host_matches_windows)
    #[must_use]
    pub fn new(fields: Fields) -> Item {
        let mut item = Item::default();
        item.apply(fields);
        item
    }

    /// GetMenuItemID の答え。
    ///
    /// # 契約
    /// - 後: サブメニューの項目は 0xFFFFFFFF、他は番号 @kani(linked_menu_targets) @test(sake::guests menuinfo::the_default_host_matches_windows)
    #[must_use]
    pub const fn number(&self) -> u32 {
        if self.sub.is_some() { u32::MAX } else { self.id }
    }

    /// 名前。無ければ空。
    ///
    /// # 契約
    /// - 後: 名前の単位 @test(sake::guests menuwide::the_default_host_matches_windows)
    #[must_use]
    pub fn name(&self) -> &[u16] {
        self.text.as_deref().absent_default(Absent::Unset)
    }

    /// 名前を sake が知らない項目 (システムメニューの、Windows の言語ごとの名前の項目) か。
    ///
    /// # 契約
    /// - 後: 名前もビットマップも無く、区切りでも持ち主が描くものでもなければ真 ([`settled`] の後の項目では、いつも偽) @test(only_system_items_have_unknown_names)
    #[must_use]
    pub const fn unnamed(&self) -> bool {
        self.text.is_none() && self.bitmap == 0 && !self.kind.has(MFT_SEPARATOR | MFT_OWNERDRAW)
    }

    /// GetMenuState の答え。`count` はサブメニューの項目の数。
    ///
    /// # 契約
    /// - 拒む: [`state_word`] の拒むものなら `None`
    /// - 後: [`state_word`] に、Windows の絵のついた項目なら 0x20000000 を足したもの @kani(menu_item_state_bits) @test(sake::guests menusep::the_default_host_matches_windows) @test(sake::guests sysmenuthick::the_default_host_matches_windows)
    #[must_use]
    pub fn state_answer(&self, count: usize) -> Option<u32> {
        let count = self.sub.map(|_| count);
        let bitmap_only = self.bitmap != 0 && self.text.is_none();
        let word = state_word(self.kind, self.state, bitmap_only, count)?;
        Some(if self.picture { word | SYSTEM_PICTURE } else { word })
    }
}

/// 種類 `kind` と状態 `state` を、名前かビットマップがあるか `shown` に合わせて整える。
///
/// # 契約
/// - 後: 何も見せず、区切りでも持ち主が描くものでもなければ、種類は区切りだけ。区切りの状態には MFS_GRAYED と MFS_DISABLED が付き、他は前のまま @kani(null_names_become_separators) @test(sake::guests menufields::the_default_host_matches_windows)
#[must_use]
pub const fn settled(kind: Kind, state: ItemState, shown: bool) -> (Kind, ItemState) {
    let kind = if shown || kind.has(MFT_SEPARATOR | MFT_OWNERDRAW) { kind } else { Kind::SEPARATOR };
    let state = if kind.has(MFT_SEPARATOR) { ItemState(state.0 | MFS_GRAYED | MFS_DISABLED) } else { state };
    (kind, state)
}

/// サブメニューを `before` から `after` に替えたとき、壊すサブメニュー。
///
/// # 契約
/// - 拒む: 前のサブメニューが無いか、後と同じなら `None`
/// - 後: 他は前のサブメニュー @kani(modified_menu_targets) @test(sake::guests menuchange::the_default_host_matches_windows)
#[must_use]
pub const fn dropped(before: Option<u32>, after: Option<u32>) -> Option<u32> {
    match (before, after) {
        (Some(old), Some(new)) if old == new => None,
        (old, _) => old,
    }
}

/// GetMenuState の答えの、種類 `kind`・状態 `state`・ビットマップだけの項目か `bitmap_only`・サブメニューの項目の数 `count` から決まるビット。
///
/// # 契約
/// - 拒む: 255 を超える項目のサブメニューは `None`
/// - 後: 種類と状態の和 (名前の無いビットマップの項目は MF_BITMAP も)。サブメニューの項目はその下位の 8 ビットに、MF_POPUP と、8 ビット左へずらした項目の数を足す @kani(menu_item_state_bits) @test(sake::guests menufields::the_default_host_matches_windows)
#[must_use]
pub fn state_word(kind: Kind, state: ItemState, bitmap_only: bool, count: Option<usize>) -> Option<u32> {
    let word = kind.0 | state.0 | if bitmap_only { MFT_BITMAP } else { 0 };
    match count {
        None => Some(word),
        Some(count) if count <= COUNT_LIMIT => Some(word & 0xFF | MF_POPUP | u32::try_from(count).ok()? << COUNT_SHIFT),
        Some(_) => None,
    }
}

#[cfg(kani)]
mod proofs;
