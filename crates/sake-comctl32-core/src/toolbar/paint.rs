//! ToolbarWindow32 の絵 (Windows 実機 guest/toolbarpaint.golden・toolbarpaint6.golden)。
//!
//! - 版 6 の平らな帯はクライアントを面の色で塗る。版 5.82 の平らな帯と、版 6 の平らでない帯は地を塗らない。
//! - 版 5.82 の平らでないボタンは、面の色に DrawEdge の EDGE_RAISED (BF_SOFT) の枠。
//! - 区切りは平らな帯だけが、左から 3 と 4 の列 (版 6 は 2 と 3) に、上下の 2 行を残して描く。
//! - 画像はボタンの横の中央、上から 3。文字は横の中央、画像の下の 1 行あけた所。
//! - 無効のボタンは、画像の透けず白くもない画素と文字を影の色にする。版 5.82 は右下へ 1 ずらした明るい色を先に敷く。

use sake_geom::{Point, Rect, Size};

use super::ENABLED;
use super::{BTNS_SEP, Button, Toolbar, art, flat};

/// 区切りの線の、区切りの左からの列 (版 5.82 と版 6)。
const LINE: i32 = 3;
const THEMED_LINE: i32 = 2;
/// 区切りの線が上下に残す行数。
const LINE_INSET: i32 = 2;
/// 画像の上の余白。
const IMAGE_TOP: i32 = 3;
/// 画像の下と文字の間。
const TEXT_GAP: i32 = 1;

/// 絵の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shade {
    /// COLOR_BTNFACE。
    Face,
    /// COLOR_BTNHIGHLIGHT。
    Highlight,
    /// COLOR_3DLIGHT。
    Light,
    /// COLOR_BTNSHADOW。
    Shadow,
    /// COLOR_3DDKSHADOW。
    DarkShadow,
    /// COLOR_BTNTEXT。
    Text,
    /// 版 6 の区切りの左の線。
    GrooveDark,
    /// 版 6 の区切りの右の線。
    GrooveLight,
}

/// 版 6 の平らな帯の地を誰が塗ったか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub enum Ground {
    /// 親が WM_ERASEBKGND で塗った。
    Parent,
    /// 誰も塗っていないので、帯が面の色で塗る。
    Face,
}

/// 描くもの一つ (座標は帯のクライアント)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Draw {
    /// 矩形を塗る。
    Fill(Rect<i32>, Shade),
    /// 画像の並びの画像を、透ける所を残して描く。
    Image {
        /// 画像の番号。
        index: u32,
        /// 左上。
        at: Point<i32>,
    },
    /// 画像の形 (透けず白くもない画素) を一色で塗る。
    Shape {
        /// 画像の番号。
        index: u32,
        /// 左上。
        at: Point<i32>,
        /// 色。
        shade: Shade,
    },
    /// 矩形を色 (0x00RRGGBB) で塗る (sake の自前の絵)。
    Own(Rect<i32>, u32),
    /// `button` 番目のボタンの文字を書く。
    Label {
        /// ボタンの番号。
        button: usize,
        /// 文字の左上。
        at: Point<i32>,
        /// 色。
        shade: Shade,
    },
}

/// `rect` を右下へ 1 ずつ。
const fn moved(point: Point<i32>) -> Point<i32> {
    Point { x: point.x.saturating_add(1), y: point.y.saturating_add(1) }
}

/// 版 5.82 の平らでないボタンの面と枠。
fn raised(rect: Rect<i32>) -> [Draw; 9] {
    let Rect { left, top, right, bottom } = rect;
    let (inner_left, inner_top) = (left.saturating_add(1), top.saturating_add(1));
    let (inner_right, inner_bottom) = (right.saturating_sub(1), bottom.saturating_sub(1));
    let fill = |left, top, right, bottom, shade| Draw::Fill(Rect { left, top, right, bottom }, shade);
    [
        fill(left, top, right, bottom, Shade::Face),
        fill(left, top, inner_right, inner_top, Shade::Highlight),
        fill(left, top, inner_left, inner_bottom, Shade::Highlight),
        fill(inner_left, inner_top, inner_right.saturating_sub(1), inner_top.saturating_add(1), Shade::Light),
        fill(inner_left, inner_top, inner_left.saturating_add(1), inner_bottom.saturating_sub(1), Shade::Light),
        fill(inner_left, inner_bottom.saturating_sub(1), inner_right, inner_bottom, Shade::Shadow),
        fill(inner_right.saturating_sub(1), inner_top, inner_right, inner_bottom, Shade::Shadow),
        fill(left, inner_bottom, right, bottom, Shade::DarkShadow),
        fill(inner_right, top, right, bottom, Shade::DarkShadow),
    ]
}

/// 区切りの二本の線。
const fn groove(rect: Rect<i32>, version6: bool) -> [Draw; 2] {
    let first = rect.left.saturating_add(if version6 { THEMED_LINE } else { LINE });
    let second = first.saturating_add(1);
    let (top, bottom) = (rect.top.saturating_add(LINE_INSET), rect.bottom.saturating_sub(LINE_INSET));
    let (dark, light) = if version6 { (Shade::GrooveDark, Shade::GrooveLight) } else { (Shade::Shadow, Shade::Highlight) };
    [Draw::Fill(Rect { left: first, top, right: second, bottom }, dark), Draw::Fill(Rect { left: second, top, right: second.saturating_add(1), bottom }, light)]
}

/// 幅 `width` の行が順に並ぶ `covered` の、真の画素の横に続く並びの矩形。
///
/// # 契約
/// - 拒む: 幅が 0 以下なら空
/// - 後: 真の画素をちょうど覆う、高さ 1 の矩形 @test(runs_cover_exactly_the_set_pixels)
#[must_use]
pub fn runs(width: i32, covered: &[bool]) -> Vec<Rect<i32>> {
    let Ok(width) = usize::try_from(width) else { return Vec::new() };
    if width == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (top, row) in (0i32..).zip(covered.chunks(width)) {
        let mut start = None;
        for (at, set) in (0i32..).zip(row.iter().copied().chain([false])) {
            match (start, set) {
                (None, true) => start = Some(at),
                (Some(left), false) => {
                    out.push(Rect { left, top, right: at, bottom: top.saturating_add(1) });
                    start = None;
                }
                _ => {}
            }
        }
    }
    out
}

/// `at` だけ動かした矩形の左・上・右・下。
///
/// # 契約
/// - 後: 左と右に `at.x`、上と下に `at.y` を足した値 @test(runs_cover_exactly_the_set_pixels)
#[must_use]
pub const fn placed(rect: Rect<i32>, at: Point<i32>) -> [i32; 4] {
    [rect.left.saturating_add(at.x), rect.top.saturating_add(at.y), rect.right.saturating_add(at.x), rect.bottom.saturating_add(at.y)]
}

impl Toolbar {
    /// ボタン `number` の画像と文字。
    fn face(&self, (number, button): (usize, &Button), rect: Rect<i32>, out: &mut Vec<Draw>) -> Option<()> {
        let enabled = match button.state {
            ENABLED => true,
            0 => false,
            _ => return None,
        };
        let width = rect.right.saturating_sub(rect.left);
        let centred = |inner: i32| rect.left.saturating_add(width.saturating_sub(inner) / 2);
        let image = self.image_size();
        let top = rect.top.saturating_add(IMAGE_TOP);
        if let Some(strip) = self.system {
            let picture = art::picture(strip, button.bitmap)?;
            let at = Point { x: centred(image.width), y: top };
            for &(part, color) in picture {
                let placed = |at: Point<i32>| {
                    let [left, top, right, bottom] = placed(part, at);
                    Rect { left, top, right, bottom }
                };
                match (enabled, self.version6) {
                    (true, _) => out.push(Draw::Own(placed(at), color)),
                    (false, true) => out.push(Draw::Fill(placed(at), Shade::Shadow)),
                    (false, false) => out.extend([Draw::Fill(placed(moved(at)), Shade::Highlight), Draw::Fill(placed(at), Shade::Shadow)]),
                }
            }
        } else if self.images != 0 {
            let index = u32::try_from(button.bitmap).ok()?;
            let at = Point { x: centred(image.width), y: top };
            match (enabled, self.version6) {
                (true, _) => out.push(Draw::Image { index, at }),
                (false, true) => out.push(Draw::Shape { index, at, shade: Shade::Shadow }),
                (false, false) => out.extend([Draw::Shape { index, at: moved(at), shade: Shade::Highlight }, Draw::Shape { index, at, shade: Shade::Shadow }]),
            }
        }
        if let Some(label) = &button.label {
            let at = Point { x: centred(label.size.width), y: top.saturating_add(image.height).saturating_add(TEXT_GAP) };
            match (enabled, self.version6) {
                (true, _) => out.push(Draw::Label { button: number, at, shade: Shade::Text }),
                (false, true) => out.push(Draw::Label { button: number, at, shade: Shade::Shadow }),
                (false, false) => out.extend([Draw::Label { button: number, at: moved(at), shade: Shade::Highlight }, Draw::Label { button: number, at, shade: Shade::Shadow }]),
            }
        }
        Some(())
    }

    /// 様式 `style`、クライアントの大きさ `client` の帯の絵。
    ///
    /// # 契約
    /// - 拒む: CreateToolbarEx の Windows の画像の帯の自前の絵の無い画像、有効と無効の他の状態や区切りの他の様式のボタン、負の画像の番号は `None`
    /// - 後: 地、ボタンの順の絵。Windows の画像の帯は [`art`] の絵 @test(a_windows_strip_draws_own_art) @test(sake::guests toolbarpaint::the_default_host_matches_windows) @test(sake::guests toolbarpaint6::the_default_host_matches_windows)
    #[must_use]
    pub fn paint(&self, style: u32, client: Size<i32>, ground: Ground) -> Option<Vec<Draw>> {
        let flat = flat(style);
        let mut out = Vec::new();
        if flat && self.version6 && ground == Ground::Face {
            out.push(Draw::Fill(Rect { left: 0, top: 0, right: client.width, bottom: client.height }, Shade::Face));
        }
        for (number, (button, rect)) in self.buttons.iter().zip(self.items(flat)).enumerate() {
            match button.style {
                BTNS_SEP if flat => out.extend(groove(rect, self.version6)),
                BTNS_SEP => {}
                0 => {
                    if !flat && !self.version6 {
                        out.extend(raised(rect));
                    }
                    self.face((number, button), rect, &mut out)?;
                }
                _ => return None,
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests;
