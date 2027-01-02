//! 箱の子の位置 (guest/shbrowse.golden)。MS Shell Dlg 8 ポイントの基準の単位 (6×13) の画素。

use super::Classic;

/// クライアントの中の四角。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    /// 左端。
    pub x: i32,
    /// 上端。
    pub y: i32,
    /// 幅。
    pub width: i32,
    /// 高さ。
    pub height: i32,
}

const fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect { x, y, width, height }
}

/// 子の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Controls {
    /// クライアントの大きさ。
    pub client: sake_geom::Size<i32>,
    /// 説明の Static。
    pub title: Rect,
    /// 状態の Static (指定が無ければ隠す)。
    pub status: Rect,
    /// 木。
    pub tree: Rect,
    /// OK。
    pub ok: Rect,
    /// Cancel。
    pub cancel: Rect,
}

/// 指定 `box_` の子の位置。状態の欄を出すと、木はその下へ移って枠の分も広がる。
///
/// # 契約
/// - 後: 子はクライアントの内で、木は説明の下で OK の上 @test(tests::the_controls_stay_inside)
#[must_use]
pub const fn controls(box_: Classic) -> Controls {
    let tree = if box_.status { rect(11, 68, 296, 182) } else { rect(13, 44, 292, 204) };
    Controls { client: sake_geom::Size { width: 318, height: 306 }, title: rect(11, 11, 296, 33), status: rect(11, 44, 296, 20), tree, ok: rect(150, 270, 75, 23), cancel: rect(231, 270, 75, 23) }
}
