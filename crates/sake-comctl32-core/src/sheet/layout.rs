//! プロパティシートのシート・タブ・ページ・下のボタンの置き場 (画素、どれもシートのクライアント座標)。
//!
//! Windows 実機 (guest/sheetsize.golden、en-US、"MS Shell Dlg" 8) で測った決まり: ページはページのひな形の大きさで、幅と高さの下限は
//! シートのひな形のタブの大きさ。クライアントはページより横に 20、縦に 69 大きい。下のボタンは右に寄せ、出さないボタンは右の外に置く。

/// 幅と高さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// 幅。
    pub width: i32,
    /// 高さ。
    pub height: i32,
}

/// 左上と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
///
/// 篩型で絞らない: 大きさはどの値でも (溢れは端に留める)
#[must_use]
pub fn sheet(template: Extent, shown: Shown) -> Sheet {
    let page = Extent { width: template.width.max(SMALLEST_PAGE.width), height: template.height.max(SMALLEST_PAGE.height) };
    let client = Extent { width: page.width.saturating_add(20), height: page.height.saturating_add(69) };
    let y = page.height.saturating_add(39);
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
        tab: Area { x: 6, y: 7, size: Extent { width: page.width.saturating_add(8), height: page.height.saturating_add(26) } },
        page: Area { x: 10, y: 29, size: page },
        buttons,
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

#[cfg(test)]
mod tests;
