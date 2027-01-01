//! プロパティシートのシート・タブ・ページ・下のボタンの置き場 (画素、どれもシートのクライアント座標)。
//!
//! Windows 実機 (guest/sheetsize.golden、en-US、"MS Shell Dlg" 8) で測った決まり: ページはページのひな形の大きさで、幅と高さの下限は
//! シートのひな形のタブの大きさ。クライアントはページより横に 20、縦に 69 大きい。下のボタンは右に寄せ、出さないボタンは右の外に置く。

/// 幅と高さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Extent {
    /// 幅。
    pub width: i32,
    /// 高さ。
    pub height: i32,
}

use sake_save::Save;

/// 左上と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub struct Area {
    /// 左。
    pub x: i32,
    /// 上。
    pub y: i32,
    /// 大きさ。
    pub size: Extent,
}

/// シートの旗の決める、下のボタンの出し方。OK と Cancel はいつも出る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    /// 適用のボタン (PSH_NOAPPLYNOW が無い)。
    pub apply: bool,
    /// ヘルプのボタン (PSH_HASHELP)。
    pub help: bool,
    /// タブに像の一覧があるか。見出しが 1 高くなる (guest/sheetpageicon.golden)。
    pub icons: bool,
}

/// 下のボタン。並びは左から OK、Cancel、適用、ヘルプ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Button {
    /// 置き場。
    pub area: Area,
    /// 見えるか。
    pub visible: bool,
}

/// シートの中の置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sheet {
    /// クライアントの大きさ。
    pub client: Extent,
    /// タブのコントロール。
    pub tab: Area,
    /// ページ。
    pub page: Area,
    /// 下のボタン。
    pub buttons: [Button; 4],
}

/// ページの大きさの下限 (シートのひな形のタブ 212x114 ダイアログの単位)。
pub const SMALLEST_PAGE: Extent = Extent { width: 318, height: 185 };
/// 下のボタンの大きさ。
pub const BUTTON: Extent = Extent { width: 75, height: 23 };
/// 隣のボタンとの左端の間隔。
const STEP: i32 = 81;
/// 右端のボタンとクライアントの右端の間。
const RIGHT: i32 = 6;

/// ページのひな形の大きさ (画素) `template` と下のボタンの出し方 `shown` のシート。
///
/// # 契約
/// - 後: ページは下限まで広げた大きさ、クライアントはそれより (20, 69) 大きく、出るボタンは右に寄せて並び、出ないボタンは右の外
///   (@test(sake_comctl32_core::sheet::layout::tests::buttons_end_at_the_right_edge))
#[must_use]
pub fn sheet(template: Extent, shown: Shown) -> Sheet {
    let page = Extent { width: template.width.max(SMALLEST_PAGE.width), height: template.height.max(SMALLEST_PAGE.height) };
    let taller = i32::from(shown.icons);
    let client = Extent { width: page.width.saturating_add(20), height: page.height.saturating_add(69).saturating_add(taller) };
    let y = page.height.saturating_add(39).saturating_add(taller);
    let flags = [true, true, shown.apply, shown.help];
    let mut buttons = flags.map(|visible| Button { area: Area { x: client.width, y, size: BUTTON }, visible });
    // 右端から左へ、出るボタンを詰める。
    let mut x = client.width.saturating_sub(RIGHT).saturating_sub(BUTTON.width);
    for button in buttons.iter_mut().rev().filter(|button| button.visible) {
        button.area.x = x;
        x = x.saturating_sub(STEP);
    }
    Sheet {
        client,
        tab: Area { x: 6, y: 7, size: Extent { width: page.width.saturating_add(8), height: page.height.saturating_add(26).saturating_add(taller) } },
        page: Area { x: 10, y: 29_i32.saturating_add(taller), size: page },
        buttons,
    }
}

/// ダイアログのひな形の大きさ: cx (下の語) と cy (上の語)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Units(pub u32);

impl Units {
    /// 二つの大きさの、幅と高さのそれぞれ大きい方。
    ///
    /// # 契約
    /// - 後: 下の語も上の語も二つの大きい方 (@test(sake_comctl32_core::sheet::layout::tests::covering_takes_each_larger_side))
    #[must_use]
    pub const fn covering(self, other: Self) -> Self {
        let (Self(one), Self(other)) = (self, other);
        let (low, high) = (one & 0xffff, one >> 16);
        let (second_low, second_high) = (other & 0xffff, other >> 16);
        let width = if low > second_low { low } else { second_low };
        let height = if high > second_high { high } else { second_high };
        Self(height << 16 | width)
    }
}

/// 辺の座標で表した長方形 (RECT)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edges {
    /// 左。
    pub left: i32,
    /// 上。
    pub top: i32,
    /// 右。
    pub right: i32,
    /// 下。
    pub bottom: i32,
}

/// 辺の座標の長方形を左上と大きさにする。
///
/// # 契約
/// - 後: 右 - 左、下 - 上の大きさ (端で止める) (@test(sake_comctl32_core::sheet::layout::tests::edges_become_a_size))
#[must_use]
pub const fn area_of(edges: Edges) -> Area {
    let size = Extent { width: edges.right.saturating_sub(edges.left), height: edges.bottom.saturating_sub(edges.top) };
    Area { x: edges.left, y: edges.top, size }
}

/// 枠を持つウィンドウの、クライアントを `client` にする大きさ。`window` と `inner` は今のウィンドウとクライアントの長方形。
///
/// # 契約
/// - 後: 今のウィンドウとクライアントの差を `client` に足した大きさ (端で止める) (@test(sake_comctl32_core::sheet::layout::tests::the_frame_is_kept))
#[must_use]
pub const fn framed(window: Edges, inner: Edges, client: Extent) -> Extent {
    let (window, inner) = (area_of(window).size, area_of(inner).size);
    Extent {
        width: client.width.saturating_add(window.width.saturating_sub(inner.width)),
        height: client.height.saturating_add(window.height.saturating_sub(inner.height)),
    }
}

/// 置き直すウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// シート。
    Sheet,
    /// シートの、番号を持つコントロール。
    Item(u32),
    /// 始めのページ。
    Page,
}

/// 置き直し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// 描き直さずに置く (MoveWindow)。シートは大きさだけを使う。
    Put(Area),
    /// 隠す (ShowWindow の SW_HIDE)。
    Hide,
    /// 並びの一番手前に出して活性にして置く (旗 0 の SetWindowPos)。
    Raise(Area),
}

/// ウィンドウ一つの置き直し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    /// 置き直すウィンドウ。
    pub target: Target,
    /// 置き直し方。
    pub act: Act,
}

/// 下のボタンの番号: OK・Cancel・適用・ヘルプ ([`Sheet::buttons`] の順)。
const BUTTON_IDS: [u32; 4] = [1, 2, 12321, 9];

/// ページに合わせてシートを置き直す順。`layout` は置き場、`window` はシートの新しいウィンドウの大きさ。
///
/// # 契約
/// - 後: シート、下のボタン四つ (出ないものは置いた後に隠す)、タブ、ページの順
///   (@test(sake_comctl32_core::sheet::layout::tests::the_page_is_placed_last) @test(sake::guests sheetpage::the_default_host_matches_windows))
#[must_use]
pub fn moves(layout: &Sheet, window: Extent) -> Vec<Move> {
    let mut out = vec![Move { target: Target::Sheet, act: Act::Put(Area { x: 0, y: 0, size: window }) }];
    for (button, id) in layout.buttons.iter().zip(BUTTON_IDS) {
        out.push(Move { target: Target::Item(id), act: Act::Put(button.area) });
        if !button.visible {
            out.push(Move { target: Target::Item(id), act: Act::Hide });
        }
    }
    out.push(Move { target: Target::Item(super::template::TAB_ID), act: Act::Put(layout.tab) });
    out.push(Move { target: Target::Page, act: Act::Raise(layout.page) });
    out
}

#[cfg(test)]
mod tests;
