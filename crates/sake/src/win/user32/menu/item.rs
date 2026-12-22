//! メニューの項目の欄と、その書き換え。
//!
//! Windows 実機 (guest/menufields.golden・menuchange.golden・menuload.golden) の項目は、どの関数で作っても同じ欄 (番号・サブメニュー・種類・状態・
//! 名前・ビットマップ・印のビットマップ・データ) を持ち、書き換えはどれも「渡した欄だけを替え、整える」([`Item::apply`]):
//! - 名前もビットマップも無く、区切りでも持ち主が描くものでもない項目は、種類が区切りだけになる (改段などの他の種類は消える)。
//! - 区切りの状態にはいつも MFS_GRAYED と MFS_DISABLED が付く (種類が区切りでなくなっても、状態は残る)。

/// 項目の種類 (MFT_*) の、ビットマップ。
pub const MFT_BITMAP: u32 = 0x0004;
/// 項目の種類の、改段 (縦の線つき)。
const MFT_MENUBARBREAK: u32 = 0x0020;
/// 項目の種類の、改段。
const MFT_MENUBREAK: u32 = 0x0040;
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
/// 項目の状態 (MFS_*) の、灰色。
pub const MFS_GRAYED: u32 = 0x0001;
/// 項目の状態の、選べないもの。
pub const MFS_DISABLED: u32 = 0x0002;
/// 項目の状態の、印。
pub const MFS_CHECKED: u32 = 0x0008;
/// 項目の状態の、強調。
const MFS_HILITE: u32 = 0x0080;
/// 項目の状態の、既定の項目。
pub const MFS_DEFAULT: u32 = 0x1000;
/// 項目の状態の全て。
const STATES: u32 = MFS_GRAYED | MFS_DISABLED | MFS_CHECKED | MFS_HILITE | MFS_DEFAULT;
/// GetMenuState の、サブメニューの項目 (MF_POPUP)。
const MF_POPUP: u32 = 0x0010;
/// GetMenuState の、サブメニューの項目の数を置くビットの位置。
const COUNT_SHIFT: u32 = 8;
/// GetMenuState が答えられるサブメニューの項目の数の上限。
const COUNT_LIMIT: usize = 0xFF;
/// GetMenuState の、Windows の絵のついたシステムメニューの項目。
const SYSTEM_PICTURE: u32 = 0x2000_0000;

/// 項目の種類 (MFT_* の組)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kind(u32);

impl Kind {
    /// 区切り。
    pub const SEPARATOR: Kind = Kind(MFT_SEPARATOR);

    /// fType の値の種類。
    ///
    /// # 契約
    /// - 拒む: MFT_* の他のビットがあれば `None` (実機は ERROR_INVALID_PARAMETER)
    /// - 後: そのままのビット @kani(append_menu_kinds) @test(sake::guests menufields::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどれでも (ビットを見るだけ)
    #[must_use]
    #[flux_rs::spec(fn(u32) -> Option<Kind>)]
    pub const fn of(bits: u32) -> Option<Kind> {
        if bits & !KINDS == 0 { Some(Kind(bits)) } else { None }
    }

    /// fType の値。
    ///
    /// # 契約
    /// - 後: [`Self::of`] へ渡したビット @kani(append_menu_kinds)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// `flags` のどれかを持つか。
    ///
    /// # 契約
    /// - 後: 共通のビットがあれば真 @kani(append_menu_kinds)
    ///
    /// 篩型で絞らない: 印はどの値でも (ビットを見るだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, u32) -> bool)]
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemState(u32);

impl ItemState {
    /// fState の値の状態。
    ///
    /// # 契約
    /// - 拒む: MFS_* の他のビットがあれば `None` (実機は ERROR_INVALID_PARAMETER)
    /// - 後: そのままのビット @kani(append_menu_kinds) @test(sake::guests menufields::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどれでも (ビットを見るだけ)
    #[must_use]
    #[flux_rs::spec(fn(u32) -> Option<ItemState>)]
    pub const fn of(bits: u32) -> Option<ItemState> {
        if bits & !STATES == 0 { Some(ItemState(bits)) } else { None }
    }

    /// AppendMenuA などの旗 `flags` の、項目の状態のビット。
    ///
    /// # 契約
    /// - 後: MF_GRAYED・MF_DISABLED・MF_CHECKED・MF_HILITE だけ (MF_DEFAULT は見ない) @kani(append_menu_kinds) @test(sake::guests menufields::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[must_use]
    #[flux_rs::spec(fn(u32) -> ItemState)]
    pub const fn flagged(flags: u32) -> ItemState {
        ItemState(flags & (STATES & !MFS_DEFAULT))
    }

    /// fState の値。
    ///
    /// # 契約
    /// - 後: [`Self::of`] へ渡したビット @kani(append_menu_kinds)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// `flags` のどれかを持つか。
    ///
    /// # 契約
    /// - 後: 共通のビットがあれば真 @kani(append_menu_kinds)
    ///
    /// 篩型で絞らない: 印はどの値でも (ビットを見るだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, u32) -> bool)]
    pub const fn has(self, flags: u32) -> bool {
        self.0 & flags != 0
    }

    /// ビット `mask` だけを `flags` のものに替えた状態。
    ///
    /// # 契約
    /// - 後: `mask` の中の MFS_* のビットは `flags` のまま、他は前のまま @kani(append_menu_kinds)
    ///
    /// 篩型で絞らない: 印はどの値でも (ビットを見るだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, u32, u32) -> ItemState)]
    pub const fn replaced(self, mask: u32, flags: u32) -> ItemState {
        ItemState(self.0 & !mask | flags & mask & STATES)
    }
}

/// 項目の印の絵 (SetMenuItemBitmaps・MIIM_CHECKMARKS) のビットマップ。無ければ 0。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    /// 印のあるときの絵。
    pub checked: u32,
    /// 印の無いときの絵。
    pub unchecked: u32,
}

/// メニューの項目。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(Option<Vec<u16>>) -> Label)]
    pub fn of(text: Option<Vec<u16>>) -> Label {
        text.map_or(Label::Null, Label::Units)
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 欄はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, Fields) -> Option<u32>)]
    pub fn apply(&mut self, fields: Fields) -> Option<u32> {
        let before = self.sub;
        self.id = fields.id.unwrap_or(self.id);
        if let Some(sub) = fields.sub {
            self.sub = (sub != 0).then_some(sub);
        }
        match fields.text {
            Some(Label::Units(text)) => self.text = Some(text),
            Some(Label::Null) => self.text = None,
            None => {}
        }
        self.bitmap = fields.bitmap.unwrap_or(self.bitmap);
        self.marks = fields.marks.unwrap_or(self.marks);
        self.data = fields.data.unwrap_or(self.data);
        let shown = self.text.is_some() || self.bitmap != 0;
        (self.kind, self.state) = settled(fields.kind.unwrap_or(self.kind), fields.state.unwrap_or(self.state), shown);
        self.measured = false;
        dropped(before, self.sub)
    }

    /// 欄 `fields` の新しい項目。
    ///
    /// # 契約
    /// - 後: 空の項目に [`Self::apply`] したもの @test(sake::guests menufields::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 欄はどの値でも (写すだけ)
    #[must_use]
    #[flux_rs::spec(fn(Fields) -> Item)]
    pub fn new(fields: Fields) -> Item {
        let mut item = Item::default();
        item.apply(fields);
        item
    }

    /// GetMenuItemID の答え。
    ///
    /// # 契約
    /// - 後: サブメニューの項目は 0xFFFFFFFF、他は番号 @kani(linked_menu_targets) @test(sake::guests menuinfo::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub const fn number(&self) -> u32 {
        if self.sub.is_some() { u32::MAX } else { self.id }
    }

    /// 名前。無ければ空。
    ///
    /// # 契約
    /// - 後: 名前の単位 @test(sake::guests menuwide::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> &[u16])]
    pub fn name(&self) -> &[u16] {
        self.text.as_deref().unwrap_or_default()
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
    ///
    /// 篩型で絞らない: 項目の数はどの値でも (比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, usize) -> Option<u32>)]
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
///
/// 篩型で絞らない: 種類と状態はどの値でも (ビットを見るだけ)
#[must_use]
#[flux_rs::spec(fn(Kind, ItemState, bool) -> (Kind, ItemState))]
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
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(Option<u32>, Option<u32>) -> Option<u32>)]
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
///
/// 篩型で絞らない: 項目の数はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(Kind, ItemState, bool, Option<usize>) -> Option<u32>)]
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
