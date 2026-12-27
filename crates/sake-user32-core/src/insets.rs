//! ウィンドウの枠の幅と、長方形の置き方の計算。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_geom::{Point, Rect, Size};

use crate::styles::{WS_BORDER, WS_CAPTION, WS_DLGFRAME, WS_THICKFRAME};

/// ウィンドウの長方形からクライアントの長方形への、四辺の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Insets {
    /// 左右と下の枠。
    pub border: i32,
    /// 上の枠 (枠と題名の欄とメニュー)。
    pub top: i32,
    /// `border` と `top` の内側の、WS_EX_CLIENTEDGE の四辺の幅 (無ければ 0)。
    pub edge: i32,
}

impl Insets {
    /// 高さ `height` のメニューの行を上の枠に足したもの。
    ///
    /// # 契約
    /// - 後: 上だけを `height` 足す (端で止まる) @test(a_menu_bar_only_grows_the_top)
    #[must_use]
    pub const fn with_bar(self, height: i32) -> Self {
        Self { top: self.top.saturating_add(height), ..self }
    }

    /// `rect` (ウィンドウの長方形) の内側のクライアントの長方形。
    ///
    /// # 契約
    /// - 後: 左・右・下を `border`、上を `top` だけ縮めた長方形 (32 ビットで回る) の、右を左より、下を上より小さくせず左・上に揃え
    ///   (実機の大きさ 0x0 のウィンドウ、guest/delphiapp.golden)、残りの幅と高さがどちらも `edge` の二倍に足りれば四辺を `edge` だけ縮める (guest/edgesmall.golden) @test(the_client_area_is_the_window_less_the_frame) @kani(user_client_edges) @test(sake::guests edgesmall::the_default_host_matches_windows)
    #[must_use]
    pub fn client(self, rect: Rect<i32>) -> Rect<i32> {
        let left = rect.left.wrapping_add(self.border);
        let top = rect.top.wrapping_add(self.top);
        let right = rect.right.wrapping_sub(self.border).max(left);
        let bottom = rect.bottom.wrapping_sub(self.border).max(top);
        let edges = i64::from(self.edge).saturating_mul(2);
        let fits = |from: i32, to: i32| i64::from(to).saturating_sub(i64::from(from)) >= edges;
        if !fits(left, right) || !fits(top, bottom) {
            return Rect { left, top, right, bottom };
        }
        Rect { left: left.wrapping_add(self.edge), top: top.wrapping_add(self.edge), right: right.wrapping_sub(self.edge), bottom: bottom.wrapping_sub(self.edge) }
    }

    /// `rect` (クライアントの長方形) を囲むウィンドウの長方形。
    ///
    /// # 契約
    /// - 後: 枠の幅だけ外へ広げた長方形 (32 ビットで回る) @kani(user_window_edges) @test(the_client_area_is_the_window_less_the_frame)
    #[must_use]
    pub const fn window(self, rect: Rect<i32>) -> Rect<i32> {
        Rect {
            left: rect.left.wrapping_sub(self.border).wrapping_sub(self.edge),
            top: rect.top.wrapping_sub(self.top).wrapping_sub(self.edge),
            right: rect.right.wrapping_add(self.border).wrapping_add(self.edge),
            bottom: rect.bottom.wrapping_add(self.border).wrapping_add(self.edge),
        }
    }

    /// クライアントの大きさが `client` の、`edge` の無い枠のウィンドウの大きさ。
    ///
    /// # 契約
    /// - 後: 幅は左右の枠、高さは上下の枠を足した大きさ (端で止まる) @test(a_framed_box_holds_its_client)
    #[must_use]
    pub const fn outer(self, client: Size<i32>) -> Size<i32> {
        Size { width: client.width.saturating_add(self.border.saturating_mul(2)), height: client.height.saturating_add(self.top).saturating_add(self.border) }
    }

    /// `edge` の無い枠のウィンドウ `window` のクライアントの長方形。潰れた向きは逆さまのまま。
    ///
    /// # 契約
    /// - 後: 左・右・下を `border`、上を `top` だけ内へ動かした長方形 (端で止まる) @test(a_framed_box_holds_its_client)
    #[must_use]
    pub const fn inner(self, window: Rect<i32>) -> Rect<i32> {
        Rect {
            left: window.left.saturating_add(self.border),
            top: window.top.saturating_add(self.top),
            right: window.right.saturating_sub(self.border),
            bottom: window.bottom.saturating_sub(self.border),
        }
    }
}

/// 枠の太さと帯の高さ (GetSystemMetrics と実行ファイルの版で決まる値)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Widths {
    /// WS_BORDER だけの枠 (SM_CXBORDER)。
    pub border: i32,
    /// WS_DLGFRAME だけの枠。
    pub dialog: i32,
    /// 太い枠の無い、題名の欄のあるウィンドウの枠。
    pub captioned: i32,
    /// 太い枠。
    pub sizing: i32,
    /// 題名の欄の高さ (SM_CYCAPTION)。
    pub caption: i32,
    /// メニューの行の高さ (SM_CYMENU)。
    pub menu: i32,
}

/// 様式 `style` とメニューの有無 `menu` の枠の幅。四辺の内側の縁 (`edge`) は 0。
///
/// # 契約
/// - 後: 枠は WS_CAPTION の二つのビットと WS_THICKFRAME で決まる。太い枠だけは `sizing - border`、上は題名の欄があれば `caption`、メニューがあれば `menu` を足す @test(the_frame_width_follows_the_style)
#[must_use]
pub const fn framed(style: u32, menu: bool, widths: Widths) -> Insets {
    let edges = style & WS_CAPTION;
    let border = match (edges, style & WS_THICKFRAME != 0) {
        (0, false) => 0,
        (0, true) => widths.sizing.saturating_sub(widths.border),
        (WS_BORDER, false) => widths.border,
        (WS_DLGFRAME, false) => widths.dialog,
        (_, false) => widths.captioned,
        (_, true) => widths.sizing,
    };
    let mut top = border;
    if edges == WS_CAPTION {
        top = top.saturating_add(widths.caption);
    }
    if menu {
        top = top.saturating_add(widths.menu);
    }
    Insets { border, top, edge: 0 }
}

/// `origin` から `by` だけ動かした点。
///
/// # 契約
/// - 後: 成分ごとの和 (端で止まる) @test(boxes_are_placed_and_trimmed)
#[must_use]
pub const fn shifted(origin: Point<i32>, by: Point<i32>) -> Point<i32> {
    Point { x: origin.x.saturating_add(by.x), y: origin.y.saturating_add(by.y) }
}

/// 左上が `corner`、大きさが `size` の長方形。
///
/// # 契約
/// - 後: 右と下は左上に大きさを足した所 (端で止まる) @test(boxes_are_placed_and_trimmed)
#[must_use]
pub const fn placed(corner: Point<i32>, size: Size<i32>) -> Rect<i32> {
    Rect { left: corner.x, top: corner.y, right: corner.x.saturating_add(size.width), bottom: corner.y.saturating_add(size.height) }
}

/// 左上が `corner`、大きさが `size` の長方形。右と下は 32 ビットで回る (SetWindowPos の座標と DT_CALCRECT の長方形)。
///
/// # 契約
/// - 後: 右と下は左と上に幅と高さを足した値 @test(wrapped_boxes_wrap) @test(sake::guests swpmove::the_default_host_matches_windows) @test(sake::guests drawtext::the_default_host_matches_windows) @kani(user_measured_text_rect)
#[must_use]
pub const fn wrapped(corner: Point<i32>, size: Size<i32>) -> Rect<i32> {
    Rect { left: corner.x, top: corner.y, right: corner.x.wrapping_add(size.width), bottom: corner.y.wrapping_add(size.height) }
}

/// `rect` の四辺を、`margins` の同じ名前の辺の幅だけ内へ動かした長方形。
///
/// # 契約
/// - 後: 左と上は足し、右と下は引いた長方形 (端で止まる) @test(boxes_are_placed_and_trimmed)
#[must_use]
pub const fn trimmed(rect: Rect<i32>, margins: Rect<i32>) -> Rect<i32> {
    Rect {
        left: rect.left.saturating_add(margins.left),
        top: rect.top.saturating_add(margins.top),
        right: rect.right.saturating_sub(margins.right),
        bottom: rect.bottom.saturating_sub(margins.bottom),
    }
}

/// 長方形 `rect` を各辺から `edge` だけ縮めたもの (潰れれば幅か高さが 0)。
///
/// # 契約
/// - 後: 四辺を内へ `edge` 動かし、右を左より、下を上より小さくしない @test(boxes_are_placed_and_trimmed)
#[must_use]
pub fn inset(rect: Rect<i32>, edge: i32) -> Rect<i32> {
    let left = rect.left.saturating_add(edge);
    let top = rect.top.saturating_add(edge);
    Rect { left, top, right: rect.right.saturating_sub(edge).max(left), bottom: rect.bottom.saturating_sub(edge).max(top) }
}

/// 大きさ `size` の箱が、範囲 `area` の幅と高さに収まるか。
///
/// # 契約
/// - 後: 幅も高さも `area` の幅と高さ以下なら真 @test(boxes_are_placed_and_trimmed)
#[must_use]
pub const fn fits(size: Size<i32>, area: Rect<i32>) -> bool {
    size.width <= area.right.saturating_sub(area.left) && size.height <= area.bottom.saturating_sub(area.top)
}
